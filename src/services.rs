//! Typed session-bus operations. Do not autostart a player or require a specific desktop.
use crate::{Command, Result};
use futures_util::{StreamExt, stream};
use serde_json::{Value, json};
use std::time::Duration;
use tokio::time::timeout;
use zbus::{Connection, Proxy, fdo::DBusProxy};

const MPRIS: &str = "org.mpris.MediaPlayer2.";
const KWIN: &str = "org.kde.KWin";

#[derive(Debug, Clone, clap::ValueEnum, serde::Deserialize, rmcp::schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
#[serde(rename_all = "kebab-case")]
pub enum MediaAction {
    Play,
    Pause,
    PlayPause,
    Stop,
    Next,
    Previous,
}

impl MediaAction {
    fn method(&self) -> &'static str {
        match self {
            Self::Play => "Play",
            Self::Pause => "Pause",
            Self::PlayPause => "PlayPause",
            Self::Stop => "Stop",
            Self::Next => "Next",
            Self::Previous => "Previous",
        }
    }
}

async fn player(
    bus: &Connection,
    dbus: &DBusProxy<'_>,
    name: &str,
) -> zbus::Result<Proxy<'static>> {
    // Pin the running owner and fetch only requested properties. GetAll includes track metadata.
    let owner = dbus.get_name_owner(name.try_into()?).await?;
    zbus::proxy::Builder::new(bus)
        .destination(owner)?
        .path("/org/mpris/MediaPlayer2")?
        .interface("org.mpris.MediaPlayer2.Player")?
        .cache_properties(zbus::proxy::CacheProperties::No)
        .build()
        .await
}

async fn workspaces(bus: &Connection, number: Option<u32>) -> Result<Value> {
    let manager = Proxy::new(
        bus,
        KWIN,
        "/VirtualDesktopManager",
        "org.kde.KWin.VirtualDesktopManager",
    )
    .await
    .map_err(|_| "workspaces_unavailable")?;
    let kwin = Proxy::new(bus, KWIN, "/KWin", KWIN)
        .await
        .map_err(|_| "workspaces_unavailable")?;
    let count: u32 = manager
        .get_property("count")
        .await
        .map_err(|_| "workspaces_unavailable")?;
    if let Some(n) = number {
        if !(1..=count).contains(&n) || n > i32::MAX as u32 {
            return Err("invalid_workspace");
        }
        let accepted: bool = kwin
            .call("setCurrentDesktop", &(n as i32,))
            .await
            .map_err(|_| "outcome_unknown")?;
        if !accepted {
            return Err("action_rejected");
        }
    }
    let current: i32 = kwin.call("currentDesktop", &()).await.map_err(|_| {
        if number.is_some() {
            "outcome_unknown"
        } else {
            "workspaces_unavailable"
        }
    })?;
    if number.is_some_and(|n| n as i32 != current) {
        return Err("outcome_unknown");
    }
    Ok(json!({"backend":"kwin","count":count,"current":current}))
}

pub async fn execute(cmd: Command) -> Result<Value> {
    let Ok(bus) = Connection::session().await else {
        return if matches!(cmd, Command::Capabilities {}) {
            Ok(json!({"session_bus":false}))
        } else {
            Err("no_session_bus")
        };
    };
    let dbus = DBusProxy::new(&bus).await.map_err(|_| "no_session_bus")?;
    let names = dbus.list_names().await.map_err(|_| "no_session_bus")?;
    let has = |name: &str| names.iter().any(|entry| entry.as_str() == name);
    let mut players: Vec<_> = names
        .iter()
        .filter_map(|n| n.as_str().strip_prefix(MPRIS).map(str::to_owned))
        .collect();
    players.sort_unstable();
    match cmd {
        Command::Capabilities {} => Ok(json!({
            "session_bus":true, "atspi":has("org.a11y.Bus"),"portal":has("org.freedesktop.portal.Desktop"),
            "screen_saver":has("org.freedesktop.ScreenSaver") || has("org.gnome.ScreenSaver"),
            "kwin":has(KWIN),"players":players.len(),"file_manager":has("org.freedesktop.FileManager1"),
            "notifications":has("org.freedesktop.Notifications"),
            "tray":has("org.kde.StatusNotifierWatcher") || has("org.freedesktop.StatusNotifierWatcher"),
            "power":has("org.freedesktop.PowerManagement")
        })),
        Command::Players {} => {
            let bus = &bus;
            let dbus = &dbus;
            let total = players.len();
            let items = stream::iter(players.into_iter().take(32))
                .map(|id| async move {
                    let name = format!("{MPRIS}{id}");
                    let state = timeout(Duration::from_millis(450), async {
                        player(bus, dbus, &name)
                            .await
                            .ok()?
                            .get_property::<String>("PlaybackStatus")
                            .await
                            .ok()
                    })
                    .await
                    .ok()
                    .flatten();
                    json!({"player":id,"status":state})
                })
                .buffered(8)
                .collect::<Vec<_>>()
                .await;
            Ok(json!({"items":items, "truncated":total > 32}))
        }
        Command::Media { player: id, action } => {
            if !players.contains(&id) {
                return Err("player_not_found");
            }
            let name = format!("{MPRIS}{id}");
            let proxy = player(&bus, &dbus, &name)
                .await
                .map_err(|_| "player_unavailable")?;
            let allowed = proxy
                .get_property::<bool>("CanControl")
                .await
                .map_err(|_| "player_unavailable")?;
            if !allowed {
                return Err("unsupported_action");
            }
            proxy
                .call::<_, _, ()>(action.method(), &())
                .await
                .map_err(|_| "outcome_unknown")?;
            Ok(json!({"sent":true}))
        }
        Command::Workspaces {} if has(KWIN) => workspaces(&bus, None).await,
        Command::Workspace { number } if has(KWIN) => workspaces(&bus, Some(number)).await,
        _ => Err("workspaces_unavailable"),
    }
}
