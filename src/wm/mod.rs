//! Compositor windows have a separate identity space from AT-SPI objects.
mod bridge;
mod protocol;
mod sway;
mod tools;
pub use tools::{Geometry, Properties, Search};

use crate::{Command, Result};
use serde::Serialize;
use serde_json::{Value, json};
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

#[derive(Default, Serialize)]
struct Request {
    op: &'static str,
    id: String,
    number: u32,
    titles: bool,
    patch: Value,
}

impl Request {
    fn spaces(number: Option<u32>) -> Self {
        Self {
            op: if number.is_some() { "switch" } else { "spaces" },
            number: number.unwrap_or(0),
            ..Self::default()
        }
    }

    fn list(titles: bool) -> Self {
        Self {
            op: "list",
            titles,
            ..Self::default()
        }
    }
}

enum Provider {
    Kwin(Connection, String),
    Gnome(Connection, String),
    Sway(PathBuf),
    Wayland,
}

pub(crate) async fn shell_lock(bus: &Connection, owner: &str) -> Option<bool> {
    let reply = bridge::gnome(
        bus,
        owner,
        &Request {
            op: "lock",
            ..Default::default()
        },
    )
    .await
    .ok()?;
    if reply["error"] == "locked" {
        return Some(true);
    }
    if !reply["error"].is_null() {
        return None;
    }
    reply["locked"].as_bool()
}

fn fingerprint(value: impl Hash) -> String {
    let mut hash = DefaultHasher::new();
    value.hash(&mut hash);
    format!("{:016x}", hash.finish())
}

impl Provider {
    async fn detect() -> Result<Self> {
        let choice = std::env::var("YDODESK_WM").unwrap_or_else(|_| "auto".into());
        if !matches!(
            choice.as_str(),
            "auto" | "kwin" | "gnome" | "sway" | "wayland"
        ) {
            return Err("invalid_backend");
        }
        let enabled = |backend: &str| choice == "auto" || choice == backend;
        if enabled("sway")
            && let Some(path) = std::env::var_os("SWAYSOCK").filter(|p| !p.is_empty())
        {
            return Ok(Self::Sway(path.into()));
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
                        Self::Kwin(bus.clone(), owner.to_string())
                    } else {
                        Self::Gnome(bus.clone(), owner.to_string())
                    });
                }
            }
        }
        if enabled("wayland") {
            Ok(Self::Wayland)
        } else {
            Err("backend_unavailable")
        }
    }

    fn name(&self) -> &'static str {
        match self {
            Self::Kwin(..) => "kwin",
            Self::Gnome(..) => "gnome",
            Self::Sway(_) => "sway",
            Self::Wayland => "wayland",
        }
    }

    fn prefix(&self) -> String {
        use std::os::unix::fs::MetadataExt;
        let stamp = match self {
            Self::Kwin(bus, owner) | Self::Gnome(bus, owner) => {
                fingerprint((bus.server_guid().as_str(), owner))
            }
            Self::Sway(path) => fingerprint((path, path.metadata().ok().map(|m| m.ino()))),
            Self::Wayland => {
                let path = PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR").unwrap_or_default())
                    .join(
                        std::env::var_os("WAYLAND_DISPLAY").unwrap_or_else(|| "wayland-0".into()),
                    );
                fingerprint((&path, path.metadata().ok().map(|m| m.ino())))
            }
        };
        format!("{}:{stamp}:", self.name())
    }

    async fn call(&self, req: Request) -> Result<Value> {
        let mut reply = match self {
            Self::Kwin(bus, owner) => bridge::kwin(bus, owner, &req).await?,
            Self::Gnome(bus, owner) => bridge::gnome(bus, owner, &req).await?,
            Self::Sway(path) => sway::call(path, &req).await?,
            Self::Wayland => tokio::task::spawn_blocking(move || protocol::call(req))
                .await
                .map_err(|_| "wayland_failed")??,
        };
        if !reply.is_object() {
            return Err("invalid_reply");
        }
        if let Some(error) = reply["error"].as_str() {
            return Err(match error {
                "stale_id" => "stale_id",
                "invalid_workspace" => "invalid_workspace",
                "unsupported_action" => "unsupported_action",
                "locked" => "locked",
                _ => "action_rejected",
            });
        }
        reply["backend"] = json!(self.name());
        Ok(reply)
    }

    async fn inventory(&self, titles: bool) -> Result<Value> {
        let mut reply = self.call(Request::list(titles)).await?;
        let rows = reply["items"].as_array_mut().ok_or("invalid_reply")?;
        let prefix = self.prefix();
        let truncated = rows.len() > 256;
        rows.truncate(256);
        for row in rows {
            let raw = row["id"].as_str().ok_or("invalid_reply")?;
            row["id"] = json!(format!("{prefix}{raw}"));
            if !titles && let Some(data) = row.as_object_mut() {
                data.remove("title");
            }
        }
        reply["truncated"] = json!(truncated);
        Ok(reply)
    }

    async fn change(&self, id: &str, action: Action, workspace: Option<u32>) -> Result<Value> {
        use Action::*;
        let raw = id.strip_prefix(&self.prefix()).ok_or("stale_id")?;
        if (action == Move) != workspace.is_some() || workspace == Some(0) {
            return Err("invalid_workspace");
        }
        let before = self.inventory(false).await?;
        let row = lookup(&before, id)?.ok_or("stale_id")?;
        let action_name = match action {
            Focus => "focus",
            Raise => "raise",
            Minimize => "minimize",
            Restore => "restore",
            Maximize => "maximize",
            Unmaximize => "unmaximize",
            Fullscreen => "fullscreen",
            Unfullscreen => "unfullscreen",
            Move => "move",
            Close => "close",
        };
        if !row["actions"]
            .as_array()
            .is_some_and(|a| a.iter().any(|v| v == action_name))
        {
            return Err("unsupported_action");
        }
        let number = workspace.unwrap_or(0);
        crate::input::check_unlocked().await?;
        self.call(Request {
            op: action_name,
            id: raw.into(),
            number,
            titles: false,
            patch: Value::Null,
        })
        .await?;
        // Never repeat a mutation. A close request may trigger a confirmation dialog.
        for delay in [0, 40, 100, 200] {
            if delay > 0 {
                tokio::time::sleep(Duration::from_millis(delay)).await;
            }
            let after = self.inventory(false).await.map_err(|_| "outcome_unknown")?;
            let found = lookup(&after, id).map_err(|_| "outcome_unknown")?;
            let verified = match (action, found) {
                (Close, None) => after["truncated"] == false && !matches!(self, Self::Wayland),
                (Focus, Some(r)) => r["active"] == true,
                (Raise, Some(r)) => r["topmost"] == true,
                (Minimize | Restore, Some(r)) => r["minimized"] == (action == Minimize),
                (Maximize | Unmaximize, Some(r)) => r["maximized"] == (action == Maximize),
                (Fullscreen | Unfullscreen, Some(r)) => r["fullscreen"] == (action == Fullscreen),
                (Move, Some(r)) => r["workspace"] == number,
                _ => false,
            };
            if verified {
                return Ok(json!({"backend":self.name(),"verified":true}));
            }
        }
        Err("outcome_unknown")
    }
}

fn lookup<'a>(list: &'a Value, id: &str) -> Result<Option<&'a Value>> {
    let mut rows = list["items"]
        .as_array()
        .ok_or("invalid_reply")?
        .iter()
        .filter(|r| r["id"] == id);
    let first = rows.next();
    if rows.next().is_some() {
        return Err("ambiguous_window");
    }
    Ok(first)
}

pub(crate) async fn wait_window(id: &str, closed: bool) -> Result<()> {
    let provider = Provider::detect().await?;
    let prefix = provider.prefix();
    let raw = id.strip_prefix(&prefix).ok_or("stale_id")?;
    if matches!(provider, Provider::Wayland) {
        return protocol::observe(raw, closed).await;
    }
    loop {
        let list = provider.inventory(false).await?;
        if list["truncated"] == true || prefix != provider.prefix() {
            return Err("incomplete_inventory");
        }
        let row = lookup(&list, id)?;
        if closed && row.is_none() || !closed && row.is_some_and(|w| w["active"] == true) {
            return Ok(());
        }
        tokio::time::sleep(Duration::from_millis(75)).await;
    }
}

pub(crate) async fn inventory() -> Result<Vec<Value>> {
    let mut list = Provider::detect().await?.inventory(false).await?;
    if list["truncated"] == true {
        return Err("incomplete_inventory");
    }
    serde_json::from_value(list["items"].take()).map_err(|_| "invalid_reply")
}

pub async fn execute(cmd: Command) -> Result<Value> {
    let provider = Provider::detect().await?;
    let number = match cmd {
        Command::Toplevels { titles } => {
            let mut list = provider.inventory(titles).await?;
            for item in list["items"].as_array_mut().ok_or("invalid_reply")? {
                if let Some(fields) = item.as_object_mut() {
                    for field in [
                        "properties",
                        "screen",
                        "geometry",
                        "client_geometry",
                        "role",
                        "class",
                        "class_name",
                        "topmost",
                    ] {
                        fields.remove(field);
                    }
                }
            }
            return Ok(list);
        }
        Command::WindowSearch(search) => return provider.search(search).await,
        Command::WindowGeometry(geometry) => return provider.place(geometry).await,
        Command::WindowState(state) => return provider.properties(state).await,
        Command::Pointer {} => return provider.pointer().await,
        Command::Window {
            id,
            action,
            workspace,
        } => return provider.change(&id, action, workspace).await,
        Command::Workspace { number: 0 } => return Err("invalid_workspace"),
        Command::Workspace { number } => Some(number),
        _ => None,
    };
    if let Provider::Kwin(bus, owner) = &provider {
        return bridge::workspaces(bus, owner, number).await;
    }
    let reply = provider.call(Request::spaces(number)).await?;
    let Some(n) = number else {
        return Ok(reply);
    };
    for _ in 0..5 {
        let now = provider
            .call(Request::spaces(None))
            .await
            .map_err(|_| "outcome_unknown")?;
        if now["current"] == n
            || now["active"]
                .as_array()
                .is_some_and(|a| a.iter().any(|v| *v == n))
        {
            return Ok(now);
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    Err("outcome_unknown")
}
