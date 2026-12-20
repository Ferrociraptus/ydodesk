//! Compositor windows have a separate identity space from AT-SPI objects.
mod bridge;
mod protocol;
mod sway;
mod tools;
mod x11;
pub use tools::{Geometry, Properties, Search};

use crate::Result;
mod model;
pub use model::*;
use model::{CompositorRequest as Request, CompositorResponse as Response};
use serde::Serialize;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::PathBuf;
use std::time::Duration;
use zbus::{Connection, fdo::DBusProxy};

#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    clap::ValueEnum,
    serde::Deserialize,
    Serialize,
    rmcp::schemars::JsonSchema,
)]
#[schemars(crate = "rmcp::schemars")]
#[serde(rename_all = "kebab-case")]
pub enum Action {
    #[serde(alias = "activate")]
    #[value(alias = "activate")]
    Focus,
    Raise,
    Minimize,
    Restore,
    Maximize,
    Unmaximize,
    Fullscreen,
    Unfullscreen,
    Move,
    Close,
}

// The typed requests are converted to wire data only by the relevant adapter.

mod backend;
use backend::{
    CompositorBackend, GnomeShellDesktopBackend, KWinDesktopBackend, SwayDesktopBackend,
    WaylandDesktopBackend,
};

pub(crate) struct DesktopBackendDispatcher(Box<dyn CompositorBackend>);

pub(crate) async fn shell_lock(bus: &Connection, owner: &str) -> Option<bool> {
    match bridge::gnome(bus, owner, &Request::Lock).await {
        Ok(Response::Lock(state)) => state,
        Err("locked") => Some(true),
        _ => None,
    }
}

fn fingerprint(value: impl Hash) -> String {
    let mut hash = DefaultHasher::new();
    value.hash(&mut hash);
    format!("{:016x}", hash.finish())
}

impl DesktopBackendDispatcher {
    pub(crate) async fn detect() -> Result<Self> {
        let choice = std::env::var("YDODESK_WM").unwrap_or_else(|_| "auto".into());
        if !matches!(
            choice.as_str(),
            "auto" | "kwin" | "gnome" | "sway" | "wayland" | "x11"
        ) {
            return Err("invalid_backend");
        }
        let enabled = |backend: &str| choice == "auto" || choice == backend;
        if enabled("x11") && (choice == "x11" || crate::x11::local()) {
            return Ok(Self(Box::new(x11::X11WindowManagerBackend::open().await?)));
        }
        if enabled("sway")
            && let Some(path) = std::env::var_os("SWAYSOCK").filter(|p| !p.is_empty())
        {
            return Ok(Self(Box::new(SwayDesktopBackend(path.into()))));
        }
        if (enabled("kwin") || enabled("gnome"))
            && let Ok(bus) = Connection::session().await
        {
            let dbus = DBusProxy::new(&bus).await.map_err(|_| "no_session_bus")?;
            for (kind, name) in [("kwin", "org.kde.KWin"), ("gnome", "org.gnome.Shell")] {
                if enabled(kind)
                    && let Ok(owner) = dbus.get_name_owner(name.try_into().unwrap()).await
                {
                    return Ok(if kind == "kwin" {
                        Self(Box::new(KWinDesktopBackend(bus.clone(), owner.to_string())))
                    } else {
                        Self(Box::new(GnomeShellDesktopBackend(
                            bus.clone(),
                            owner.to_string(),
                        )))
                    });
                }
            }
        }
        if enabled("wayland") {
            Ok(Self(Box::new(WaylandDesktopBackend)))
        } else {
            Err("backend_unavailable")
        }
    }

    fn name(&self) -> &'static str {
        self.0.name()
    }

    fn prefix(&self) -> String {
        format!("{}:{}:", self.0.name(), self.0.stamp())
    }

    async fn inventory(&self, titles: bool) -> Result<WindowInventory> {
        let Response::Windows(mut list) = self.0.request(Request::List { titles }).await? else {
            return Err("invalid_reply");
        };
        list.backend = self.name();
        list.truncated |= list.items.len() > 256;
        list.items.truncate(256);
        let prefix = self.prefix();
        for row in &mut list.items {
            if row.id.is_empty() {
                return Err("invalid_reply");
            }
            row.id.insert_str(0, &prefix);
            if !titles {
                row.title = None;
            }
        }
        Ok(list)
    }

    async fn apply(&self, req: Request) -> Result<()> {
        crate::input::check_unlocked().await?;
        match self.0.request(req).await? {
            Response::Accepted => Ok(()),
            _ => Err("outcome_unknown"),
        }
    }

    pub(crate) async fn change(
        &self,
        id: &str,
        action: Action,
        workspace: Option<u32>,
    ) -> Result<VerifiedWindowChange> {
        self.checked_change(id, action, workspace, None).await
    }

    pub(crate) async fn refocus(&self, id: &str, pid: u32) -> Result<VerifiedWindowChange> {
        self.checked_change(id, Action::Focus, None, Some(pid))
            .await
    }

    async fn checked_change(
        &self,
        id: &str,
        action: Action,
        workspace: Option<u32>,
        pinned_pid: Option<u32>,
    ) -> Result<VerifiedWindowChange> {
        use Action::*;
        let raw = id.strip_prefix(&self.prefix()).ok_or("stale_id")?;
        if (action == Move) != workspace.is_some() || workspace == Some(0) {
            return Err("invalid_workspace");
        }
        let before = self.inventory(false).await?;
        let row = lookup(&before, id)?.ok_or("stale_id")?;
        if let Some(pid) = pinned_pid {
            if before.truncated || row.pid != Some(pid) {
                return Err("target_lost");
            }
            if multiple_active_windows(&before) {
                return Err("ambiguous_window");
            }
            if row.active == Some(true) {
                return Ok(VerifiedWindowChange {
                    backend: self.name(),
                    verified: true,
                    applied: None,
                });
            }
        }
        if !row.actions.contains(&action) {
            return Err("unsupported_action");
        }
        self.apply(Request::Change {
            id: raw.into(),
            action,
            workspace,
        })
        .await?;
        for delay in [0, 40, 100, 200] {
            if delay > 0 {
                tokio::time::sleep(Duration::from_millis(delay)).await;
            }
            let after = self.inventory(false).await.map_err(|_| "outcome_unknown")?;
            let found = lookup(&after, id).map_err(|_| "outcome_unknown")?;
            if let Some(pid) = pinned_pid
                && (after.truncated
                    || found.and_then(|w| w.pid) != Some(pid)
                    || multiple_active_windows(&after))
            {
                return Err("outcome_unknown");
            }
            let verified = match (action, found) {
                (Close, None) => !after.truncated && !self.0.event_wait(),
                (Focus, Some(r)) => r.active == Some(true),
                (Raise, Some(r)) => r.topmost == Some(true),
                (Minimize | Restore, Some(r)) => r.minimized == Some(action == Minimize),
                (Maximize | Unmaximize, Some(r)) => r.maximized == Some(action == Maximize),
                (Fullscreen | Unfullscreen, Some(r)) => r.fullscreen == Some(action == Fullscreen),
                (Move, Some(r)) => r.workspace == workspace.map(i64::from),
                _ => false,
            };
            if verified {
                return Ok(VerifiedWindowChange {
                    backend: self.name(),
                    verified,
                    applied: None,
                });
            }
        }
        Err("outcome_unknown")
    }

    pub(crate) async fn toplevels(&self, titles: bool) -> Result<WindowInventory> {
        let mut list = self.inventory(titles).await?;
        for row in &mut list.items {
            row.properties.clear();
            row.screen = None;
            row.geometry = None;
            row.client_geometry = None;
            row.role = None;
            row.class = None;
            row.class_name = None;
            row.topmost = None;
        }
        Ok(list)
    }

    async fn read_workspaces(&self) -> Result<WorkspaceInventory> {
        let Response::Workspaces(mut list) = self.0.request(Request::Workspaces).await? else {
            return Err("invalid_reply");
        };
        list.backend = self.name();
        Ok(list)
    }

    pub(crate) async fn workspaces(&self, number: Option<u32>) -> Result<WorkspaceInventory> {
        let Some(n) = number else {
            return self.read_workspaces().await;
        };
        if n == 0 {
            return Err("invalid_workspace");
        }
        crate::input::check_unlocked().await?;
        if let Response::Workspaces(mut list) = self.0.request(Request::Switch(n)).await? {
            list.backend = self.name();
            if list.current == Some(n) {
                return Ok(list);
            }
        }
        for _ in 0..5 {
            let now = self
                .read_workspaces()
                .await
                .map_err(|_| "outcome_unknown")?;
            if now.current == Some(n) || now.active.as_ref().is_some_and(|v| v.contains(&n)) {
                return Ok(now);
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        Err("outcome_unknown")
    }
}

fn multiple_active_windows(list: &WindowInventory) -> bool {
    list.items
        .iter()
        .filter(|window| window.active == Some(true))
        .nth(1)
        .is_some()
}

fn lookup<'a>(list: &'a WindowInventory, id: &str) -> Result<Option<&'a WindowSnapshot>> {
    let mut rows = list.items.iter().filter(|r| r.id == id);
    let first = rows.next();
    if rows.next().is_some() {
        return Err("ambiguous_window");
    }
    Ok(first)
}

pub(crate) async fn wait_window(id: &str, closed: bool) -> Result<()> {
    let provider = DesktopBackendDispatcher::detect().await?;
    let prefix = provider.prefix();
    let raw = id.strip_prefix(&prefix).ok_or("stale_id")?;
    if provider.0.event_wait() {
        return protocol::observe(raw, closed).await;
    }
    loop {
        let list = provider.inventory(false).await?;
        if list.truncated || prefix != provider.prefix() {
            return Err("incomplete_inventory");
        }
        let row = lookup(&list, id)?;
        if closed && row.is_none() || !closed && row.is_some_and(|w| w.active == Some(true)) {
            return Ok(());
        }
        tokio::time::sleep(Duration::from_millis(75)).await;
    }
}

pub(crate) async fn inventory() -> Result<Vec<WindowSnapshot>> {
    let list = DesktopBackendDispatcher::detect()
        .await?
        .inventory(false)
        .await?;
    if list.truncated {
        return Err("incomplete_inventory");
    }
    Ok(list.items)
}
