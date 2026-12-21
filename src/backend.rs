//! Typed desktop operations. Resolve each optional provider only when needed.
mod dispatch;

use crate::{
    Result, agent, apps, paths, services, vision,
    wm::{self, DesktopBackendDispatcher},
};

use tokio::sync::{Mutex, OnceCell, Semaphore};

pub(crate) struct DesktopBackend {
    pub(crate) uncertain: std::sync::atomic::AtomicBool,
    pub(crate) stream: input::stream::ScreenCastSession,
    paused: std::sync::atomic::AtomicBool,
    pub(crate) events: OnceCell<tokio::sync::watch::Receiver<()>>,
    pub(crate) agent: agent::State,
    pub(crate) scripts: crate::javascript::Scripts,
    pub(crate) access: OnceCell<atspi_connection::AccessibilityConnection>,
    pub(crate) writes: Mutex<Option<input::Session>>,
    templates: vision::Templates,
    readers: Semaphore,
}

impl DesktopBackend {
    pub(crate) fn new() -> Self {
        Self {
            stream: Default::default(),
            paused: Default::default(),
            uncertain: Default::default(),
            events: OnceCell::new(),
            agent: agent::State::default(),
            scripts: Default::default(),
            access: OnceCell::new(),
            writes: Mutex::new(None),
            templates: vision::Templates::default(),
            readers: Semaphore::new(4),
        }
    }
}

/// Concrete results up to the transport or script boundary.
#[derive(serde::Serialize)]
#[serde(untagged)]
pub(crate) enum DesktopResponse {
    Status(input::SessionStatus),
    Session(input::SessionInfo),
    Input(InputReceipt),
    Strokes(paths::StrokeReceipt),
    ClientMap(paths::ClientMap),
    Ui(agent::UiSnapshot),
    Target(agent::TargetBinding),
    Projection(crate::probes::Projection),
    Binding(crate::probes::Binding),
    Diagnosis(crate::probes::Diagnosis),
    Windows(wm::WindowInventory),
    WindowChange(wm::VerifiedWindowChange),
    Pointer(wm::PointerPosition),
    Workspaces(wm::WorkspaceInventory),
    Pixel(pixel::PixelSample),
    Stream(stream::ScreenCastResult),
    Screenshot(capture::Screenshot),
    Outputs(display::DisplayInventory),
    Inventory(a::Inventory),
    Tree(a::Tree),
    Element(Box<a::Element>),
    Cell(Box<a::Cell>),
    Content(a::Content),
    Match(a::Match),
    Fill(a::FillReceipt),
    Dialog(a::dialog::Receipt),
    Observations(crate::observe::Report),
    FileCheck(crate::file_check::Receipt),
    Values(a::ValuesReceipt),
    Color(crate::color::ColorReceipt),
    Edit(a::EditReceipt),
    App(apps::ApplicationReply),
    Services(services::ServiceReply),
    Analysis(vision::Analysis),
    Template(vision::TemplateInfo),
    Locations(vision::Locations),
}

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
use crate::input::{
    self, Devices, InputReceipt, InputRequest, KeyboardCommand, PointerCommand, grants,
};
type SessionSlot = Option<input::Session>;

pub(crate) trait SessionPermissionBackend {
    async fn status(&self) -> input::SessionStatus;
    async fn configure(
        &self,
        slot: &mut SessionSlot,
        devices: Devices,
    ) -> Result<input::SessionInfo>;
    async fn permissions(
        &self,
        operation: grants::Operation,
        devices: Devices,
    ) -> Result<grants::GrantInfo>;
}
impl SessionPermissionBackend for DesktopBackend {
    async fn status(&self) -> input::SessionStatus {
        input::status().await
    }
    async fn configure(
        &self,
        slot: &mut SessionSlot,
        devices: Devices,
    ) -> Result<input::SessionInfo> {
        input::configure(slot, devices).await
    }
    async fn permissions(
        &self,
        operation: grants::Operation,
        devices: Devices,
    ) -> Result<grants::GrantInfo> {
        grants::manage(operation, devices).await
    }
}

use crate::accessibility as a;
pub(crate) trait AccessibilityBackend {
    async fn inventory(&self, request: a::Listing) -> Result<a::Inventory>;
    async fn search(&self, request: a::Find) -> Result<a::Tree>;
    async fn cell(&self, id: &str, row: i32, column: i32) -> Result<a::Cell>;
    async fn wait_for(&self, id: &str, condition: a::Condition, ms: u64) -> Result<a::Match>;
    async fn inspect(&self, id: &str) -> Result<a::Element>;
    async fn read(&self, id: &str, offset: i32, limit: i32) -> Result<a::Content>;
    async fn values(&self, ids: &[String], set: Option<&[f64]>) -> Result<a::ValuesReceipt>;
    async fn edit(&self, id: &str, cmd: a::Edit) -> Result<a::EditReceipt>;
}

use crate::{capture, display, input::stream, pixel};
pub(crate) trait ScreenCaptureBackend {
    async fn outputs(&self) -> Result<display::DisplayInventory>;
    async fn screenshot(
        &self,
        output: Option<String>,
        region: Option<String>,
        max_edge: Option<u32>,
    ) -> Result<capture::Screenshot>;
    async fn capture_element(&self, id: &str, allow_full: bool) -> Result<capture::Screenshot>;
    async fn sample(&self, q: pixel::PixelSampleRequest) -> Result<pixel::PixelSample>;
    async fn screen_cast(
        &self,
        op: stream::ScreenCastOperation,
    ) -> Result<stream::ScreenCastResult>;
}
impl ScreenCaptureBackend for DesktopBackend {
    async fn outputs(&self) -> Result<display::DisplayInventory> {
        tokio::task::spawn_blocking(display::outputs)
            .await
            .map_err(|_| "wayland_failed")?
    }
    async fn screenshot(
        &self,
        output: Option<String>,
        region: Option<String>,
        max_edge: Option<u32>,
    ) -> Result<capture::Screenshot> {
        capture::save(output, region, max_edge).await
    }
    async fn capture_element(&self, id: &str, allow_full: bool) -> Result<capture::Screenshot> {
        self.element_shot(id, allow_full).await
    }
    async fn sample(&self, q: pixel::PixelSampleRequest) -> Result<pixel::PixelSample> {
        q.run(&self.stream).await
    }
    async fn screen_cast(
        &self,
        op: stream::ScreenCastOperation,
    ) -> Result<stream::ScreenCastResult> {
        self.stream.manage(op).await
    }
}

pub(crate) trait KeyboardInputBackend {
    async fn keyboard(
        &self,
        slot: &mut SessionSlot,
        command: KeyboardCommand,
    ) -> Result<InputReceipt>;
}
impl KeyboardInputBackend for DesktopBackend {
    async fn keyboard(
        &self,
        slot: &mut SessionSlot,
        command: KeyboardCommand,
    ) -> Result<InputReceipt> {
        input::send(slot, InputRequest::Keyboard(command)).await
    }
}

pub(crate) trait PointerInputBackend {
    async fn pointer(
        &self,
        slot: &mut SessionSlot,
        command: PointerCommand,
    ) -> Result<InputReceipt>;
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
    async fn pointer(
        &self,
        slot: &mut SessionSlot,
        mut command: PointerCommand,
    ) -> Result<InputReceipt> {
        if let PointerCommand::Move(m) | PointerCommand::Drag { motion: m, .. } = &mut command {
            self.map_motion(m).await?;
        }
        input::send(slot, InputRequest::Pointer(command)).await
    }
    async fn pointer_position(&self) -> Result<wm::PointerPosition> {
        DesktopBackendDispatcher::detect().await?.pointer().await
    }
}
