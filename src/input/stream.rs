//! A portal grant lives on a private bus connection. No frames between requests.
use super::{
    Connection, Options, OwnedObjectPath, PATH, Proxy, Reply, Result, SERVICE, check_unlocked,
    request,
};
use crate::{capture, vision};
use image::RgbImage;
use rmcp::schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Value, json};
use std::{os::fd::OwnedFd, process::Stdio, time::Duration};
use tokio::{io::AsyncReadExt, process::Command, sync::Mutex};

#[derive(Debug, Clone, clap::ValueEnum, Deserialize, JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
#[serde(rename_all = "lowercase")]
pub enum ScreenCastOperation {
    Open,
    Save,
    Close,
}

struct MonitorSharingGrant {
    portal: Proxy<'static>,
    handle: OwnedObjectPath,
    node: u32,
}

#[derive(Default)]
pub struct ScreenCastSession(Mutex<Option<MonitorSharingGrant>>);

impl ScreenCastSession {
    pub async fn manage(&self, op: ScreenCastOperation) -> Result<Value> {
        match op {
            ScreenCastOperation::Close => {
                self.0.lock().await.take();
                Ok(json!({"open":false}))
            }
            ScreenCastOperation::Open => {
                let mut slot = self.0.lock().await;
                check_unlocked().await?;
                if slot.is_none() {
                    let bus = Connection::session().await.map_err(|_| "no_session_bus")?;
                    let portal =
                        Proxy::new(&bus, SERVICE, PATH, "org.freedesktop.portal.ScreenCast")
                            .await
                            .map_err(|_| "portal_unavailable")?;
                    let mut created = request(&portal, "CreateSession", None, 0, None).await?;
                    let path = created
                        .remove("session_handle")
                        .and_then(|v| String::try_from(v).ok())
                        .ok_or("portal_reply")?;
                    let handle = OwnedObjectPath::try_from(path).map_err(|_| "portal_reply")?;
                    request(&portal, "SelectSources", Some(&handle), 0, None).await?;
                    let mut started = request(&portal, "Start", Some(&handle), 0, None).await?;
                    let streams = started
                        .remove("streams")
                        .and_then(|v| Vec::<(u32, Reply)>::try_from(v).ok())
                        .ok_or("portal_reply")?;
                    let [(node, _)] = streams.as_slice() else {
                        return Err("ambiguous_output");
                    };
                    check_unlocked().await?;
                    *slot = Some(MonitorSharingGrant {
                        portal,
                        handle,
                        node: *node,
                    });
                }
                Ok(json!({"open":true,"backend":"screencast"}))
            }
            ScreenCastOperation::Save => {
                let mut out = capture::persist(self.frame().await?).await?;
                out["backend"] = json!("screencast");
                Ok(out)
            }
        }
    }

    pub async fn frame(&self) -> Result<RgbImage> {
        let mut slot = self.0.lock().await;
        let grant = slot.take().ok_or("stream_required")?;
        check_unlocked().await?;
        let remote: zbus::zvariant::OwnedFd = grant
            .portal
            .call("OpenPipeWireRemote", &(&grant.handle, Options::new()))
            .await
            .map_err(|_| "stream_closed")?;
        let image = tokio::time::timeout(
            Duration::from_secs(8),
            read_frame(remote.into(), grant.node),
        )
        .await
        .map_err(|_| "stream_timeout")??;
        check_unlocked().await?;
        *slot = Some(grant);
        Ok(image)
    }
}

// The child receives only the portal-scoped PipeWire remote on stdin.
// Fixed pipeline, no shell, user-supplied arguments, paths or background recorder.
async fn read_frame(fd: OwnedFd, node: u32) -> Result<RgbImage> {
    let bad = "frame_unavailable";
    let mut child = Command::new("gst-launch-1.0")
        .args([
            "-q",
            "pipewiresrc",
            "fd=0",
            &format!("path={node}"),
            "num-buffers=1",
            "!",
            "videoconvert",
            "!",
            "video/x-raw,format=RGB",
            "!",
            "pngenc",
            "snapshot=true",
            "!",
            "fdsink",
            "fd=1",
        ])
        .stdin(Stdio::from(fd))
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .map_err(|_| "gstreamer_unavailable")?;
    let mut data = Vec::new();
    const MAX: u64 = 32 * 1024 * 1024;
    child
        .stdout
        .take()
        .ok_or(bad)?
        .take(MAX + 1)
        .read_to_end(&mut data)
        .await
        .map_err(|_| bad)?;
    if data.len() as u64 > MAX || !child.wait().await.map_err(|_| bad)?.success() {
        return Err(bad);
    }
    tokio::task::spawn_blocking(move || vision::decode_bytes(data, 8192))
        .await
        .map_err(|_| bad)?
}
