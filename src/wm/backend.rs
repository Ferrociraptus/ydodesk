//! Native compositor adapters. Bind every request to the discovered owner.
use super::{Connection, PathBuf, Request, Result, Value, bridge, fingerprint, protocol, sway};
use async_trait::async_trait;
use std::os::unix::fs::MetadataExt;

#[async_trait]
pub(super) trait DesktopBackend: Send + Sync {
    fn name(&self) -> &'static str;
    fn stamp(&self) -> String;
    async fn request(&self, req: Request) -> Result<Value>;
    fn pointer_readback(&self) -> bool {
        false
    }
    fn paired_geometry(&self) -> bool {
        false
    }
    fn event_wait(&self) -> bool {
        false
    }
    async fn workspaces(&self, _: Option<u32>) -> Option<Result<Value>> {
        None
    }
}

pub(super) struct KWinDesktopBackend(pub Connection, pub String);
pub(super) struct GnomeShellDesktopBackend(pub Connection, pub String);
pub(super) struct SwayDesktopBackend(pub PathBuf);
pub(super) struct WaylandDesktopBackend;

#[async_trait]
impl DesktopBackend for KWinDesktopBackend {
    fn name(&self) -> &'static str {
        "kwin"
    }
    fn stamp(&self) -> String {
        fingerprint((self.0.server_guid().as_str(), &self.1))
    }
    fn pointer_readback(&self) -> bool {
        true
    }
    async fn request(&self, req: Request) -> Result<Value> {
        bridge::kwin(&self.0, &self.1, &req).await
    }
    async fn workspaces(&self, number: Option<u32>) -> Option<Result<Value>> {
        Some(bridge::workspaces(&self.0, &self.1, number).await)
    }
}

#[async_trait]
impl DesktopBackend for GnomeShellDesktopBackend {
    fn name(&self) -> &'static str {
        "gnome"
    }
    fn stamp(&self) -> String {
        fingerprint((self.0.server_guid().as_str(), &self.1))
    }
    fn pointer_readback(&self) -> bool {
        true
    }
    async fn request(&self, req: Request) -> Result<Value> {
        bridge::gnome(&self.0, &self.1, &req).await
    }
}

fn socket_stamp(path: &std::path::Path) -> String {
    fingerprint((path, path.metadata().ok().map(|m| m.ino())))
}

#[async_trait]
impl DesktopBackend for SwayDesktopBackend {
    fn name(&self) -> &'static str {
        "sway"
    }
    fn stamp(&self) -> String {
        socket_stamp(&self.0)
    }
    fn paired_geometry(&self) -> bool {
        true
    }
    async fn request(&self, req: Request) -> Result<Value> {
        sway::call(&self.0, &req).await
    }
}

#[async_trait]
impl DesktopBackend for WaylandDesktopBackend {
    fn name(&self) -> &'static str {
        "wayland"
    }
    fn stamp(&self) -> String {
        socket_stamp(
            &PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR").unwrap_or_default())
                .join(std::env::var_os("WAYLAND_DISPLAY").unwrap_or_else(|| "wayland-0".into())),
        )
    }
    fn event_wait(&self) -> bool {
        true
    }
    async fn request(&self, req: Request) -> Result<Value> {
        tokio::task::spawn_blocking(move || protocol::call(req))
            .await
            .map_err(|_| "wayland_failed")?
    }
}
