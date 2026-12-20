//! Typed desktop operations. Resolve each optional provider only when needed.
use crate::{
    DesktopBackend, Result,
    wm::{self, DesktopBackendDispatcher},
};

pub(crate) trait WindowManagementBackend {
    async fn toplevels(&self, titles: bool) -> Result<wm::WindowInventory>;
    async fn search_windows(&self, q: wm::Search) -> Result<wm::WindowInventory>;
    async fn place_window(&self, q: wm::Geometry) -> Result<wm::VerifiedWindowChange>;
    async fn update_window(&self, q: wm::Properties) -> Result<wm::VerifiedWindowChange>;
    async fn change_window(
        &self,
        id: &str,
        action: wm::Action,
        workspace: Option<u32>,
    ) -> Result<wm::VerifiedWindowChange>;
}
pub(crate) trait WorkspaceManagementBackend {
    async fn workspaces(&self) -> Result<wm::WorkspaceInventory>;
    async fn switch_workspace(&self, number: u32) -> Result<wm::WorkspaceInventory>;
}
pub(crate) trait PointerInputBackend {
    async fn pointer_position(&self) -> Result<wm::PointerPosition>;
}
impl WindowManagementBackend for DesktopBackend {
    async fn toplevels(&self, titles: bool) -> Result<wm::WindowInventory> {
        DesktopBackendDispatcher::detect()
            .await?
            .toplevels(titles)
            .await
    }
    async fn search_windows(&self, q: wm::Search) -> Result<wm::WindowInventory> {
        DesktopBackendDispatcher::detect().await?.search(q).await
    }
    async fn place_window(&self, q: wm::Geometry) -> Result<wm::VerifiedWindowChange> {
        DesktopBackendDispatcher::detect().await?.place(q).await
    }
    async fn update_window(&self, q: wm::Properties) -> Result<wm::VerifiedWindowChange> {
        DesktopBackendDispatcher::detect()
            .await?
            .properties(q)
            .await
    }
    async fn change_window(
        &self,
        id: &str,
        action: wm::Action,
        workspace: Option<u32>,
    ) -> Result<wm::VerifiedWindowChange> {
        DesktopBackendDispatcher::detect()
            .await?
            .change(id, action, workspace)
            .await
    }
}
impl WorkspaceManagementBackend for DesktopBackend {
    async fn workspaces(&self) -> Result<wm::WorkspaceInventory> {
        DesktopBackendDispatcher::detect()
            .await?
            .workspaces(None)
            .await
    }
    async fn switch_workspace(&self, number: u32) -> Result<wm::WorkspaceInventory> {
        DesktopBackendDispatcher::detect()
            .await?
            .workspaces(Some(number))
            .await
    }
}
impl PointerInputBackend for DesktopBackend {
    async fn pointer_position(&self) -> Result<wm::PointerPosition> {
        DesktopBackendDispatcher::detect().await?.pointer().await
    }
}
