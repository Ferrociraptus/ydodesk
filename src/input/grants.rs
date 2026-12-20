//! One-use RemoteDesktop tokens. Only the secret service receives their contents.
use super::{Devices, Result, Session, check_unlocked};
#[derive(serde::Serialize)]
#[serde(untagged)]
pub enum GrantInfo {
    Grant {
        granted: u32,
        saved: bool,
        restore_requested: bool,
    },
    State {
        requested: u32,
        saved: bool,
    },
}
use std::{fs::File, path::PathBuf, process::Stdio, time::Duration};
use tokio::{io::AsyncWriteExt, process::Command, time::timeout};

#[derive(Debug, Clone, Copy, clap::ValueEnum)]
pub enum Operation {
    Grant,
    Status,
    Revoke,
}

pub struct Store {
    mask: u32,
    _lock: File,
}

const BAD: &str = "secret_service_unavailable";

impl Store {
    pub fn open(mask: u32) -> Result<Self> {
        use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
        let dir = PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR").ok_or(BAD)?);
        let m = dir.symlink_metadata().map_err(|_| BAD)?;
        if !dir.is_absolute()
            || !m.is_dir()
            || m.uid() != rustix::process::getuid().as_raw()
            || m.mode() & 0o077 != 0
        {
            return Err(BAD);
        }
        let file = File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .mode(0o600)
            .open(dir.join(format!("ydodesk-remote-{mask}.lock")))
            .map_err(|_| BAD)?;
        file.try_lock().map_err(|_| "permission_busy")?;
        Ok(Self { mask, _lock: file })
    }

    pub async fn secret(&self, action: &str, value: Option<&str>) -> Result<Option<String>> {
        timeout(Duration::from_secs(8), async {
            let mut cmd = Command::new("secret-tool");
            cmd.arg(action);
            if action == "store" {
                cmd.arg("--label=ydodesk RemoteDesktop");
            }
            let mut child = cmd
                .args([
                    "application",
                    "ydodesk",
                    "interface",
                    "RemoteDesktop",
                    "devices",
                    &self.mask.to_string(),
                ])
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .kill_on_drop(true)
                .spawn()
                .map_err(|_| BAD)?;
            if let Some(value) = value {
                child
                    .stdin
                    .take()
                    .ok_or(BAD)?
                    .write_all(value.as_bytes())
                    .await
                    .map_err(|_| BAD)?;
            }
            let out = child.wait_with_output().await.map_err(|_| BAD)?;
            if !out.status.success() {
                if action == "lookup" && out.status.code() == Some(1) && out.stderr.is_empty() {
                    return Ok(None);
                }
                return Err(BAD);
            }
            if action != "lookup" {
                return Ok(None);
            }
            let token = String::from_utf8(out.stdout).map_err(|_| BAD)?;
            if token.is_empty() || token.len() > 4096 || token.contains('\0') {
                return Err(BAD);
            }
            Ok(Some(token))
        })
        .await
        .map_err(|_| BAD)?
    }
}

pub async fn manage(operation: Operation, devices: Devices) -> Result<GrantInfo> {
    use Operation::*;
    let mask = match devices {
        Devices::Keyboard => 1,
        Devices::Pointer => 2,
        Devices::Both => 3,
        Devices::Close => return Err("invalid_devices"),
    };
    check_unlocked().await?;
    if matches!(operation, Grant) {
        let session = Session::start(mask, true).await?;
        return Ok(GrantInfo::Grant {
            granted: session.granted,
            saved: session.saved,
            restore_requested: session.restoring,
        });
    }
    let store = Store::open(mask)?;
    let exists = store.secret("lookup", None).await?.is_some();
    if matches!(operation, Revoke) && exists {
        store.secret("clear", None).await?;
    }
    Ok(GrantInfo::State {
        requested: mask,
        saved: exists && matches!(operation, Status),
    })
}
