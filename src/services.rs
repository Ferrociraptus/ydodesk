//! Typed session-bus operations. Do not autostart a player or require a specific desktop.
use crate::{Command, Result};
use futures_util::{StreamExt, stream};
#[derive(serde::Serialize)]
pub struct PlayerInfo {
    player: String,
    status: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    actions: Option<Option<Vec<&'static str>>>,
}

#[derive(serde::Serialize)]
#[serde(untagged)]
pub enum ServiceReply {
    Playback {
        player: String,
        status: String,
    },
    Unavailable {
        session_bus: bool,
    },
    Capabilities {
        session_bus: bool,
        atspi: bool,
        portal: bool,
        screen_saver: bool,
        kwin: bool,
        gnome_shell: bool,
        players: usize,
        file_manager: bool,
        notifications: bool,
        tray: bool,
        power: bool,
    },
    Players {
        items: Vec<PlayerInfo>,
        truncated: bool,
    },
    Sent {
        sent: bool,
    },
}
use std::time::Duration;
use tokio::time::timeout;
use zbus::{Connection, Proxy, fdo::DBusProxy};

const MPRIS: &str = "org.mpris.MediaPlayer2.";
// MPRIS 2.2 fixes the object path. Each player instance has a different bus name.
const PLAYER_PATH: &str = "/org/mpris/MediaPlayer2";

#[derive(Debug, Clone, clap::ValueEnum, serde::Deserialize, rmcp::schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
#[serde(rename_all = "lowercase")]
pub enum Playback {
    Playing,
    Paused,
    Stopped,
}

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
    fn capability(&self) -> &'static str {
        match self {
            Self::Play => "CanPlay",
            Self::Pause | Self::PlayPause => "CanPause",
            Self::Stop => "CanControl",
            Self::Next => "CanGoNext",
            Self::Previous => "CanGoPrevious",
        }
    }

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
        .path(PLAYER_PATH)?
        .interface("org.mpris.MediaPlayer2.Player")?
        .cache_properties(zbus::proxy::CacheProperties::No)
        .build()
        .await
}

async fn player_actions(proxy: &Proxy<'_>) -> Option<Vec<&'static str>> {
    if !proxy.get_property::<bool>("CanControl").await.ok()? {
        return Some(Vec::new());
    }
    let (play, pause, next, previous) = tokio::join!(
        proxy.get_property::<bool>("CanPlay"),
        proxy.get_property::<bool>("CanPause"),
        proxy.get_property::<bool>("CanGoNext"),
        proxy.get_property::<bool>("CanGoPrevious"),
    );
    let pause = pause.ok()?;
    let flags = [
        ("play", play.ok()?),
        ("pause", pause),
        ("play-pause", pause),
        ("stop", true),
        ("next", next.ok()?),
        ("previous", previous.ok()?),
    ];
    Some(
        flags
            .into_iter()
            .filter_map(|(name, available)| available.then_some(name))
            .collect(),
    )
}

async fn player_info(
    bus: &Connection,
    dbus: &DBusProxy<'_>,
    id: &str,
    actions: bool,
) -> PlayerInfo {
    let mut item = PlayerInfo {
        player: id.to_owned(),
        status: None,
        actions: actions.then_some(None),
    };
    let _ = timeout(Duration::from_millis(450), async {
        let Ok(proxy) = player(bus, dbus, &format!("{MPRIS}{id}")).await else {
            return;
        };
        item.status = proxy.get_property::<String>("PlaybackStatus").await.ok();
        if actions {
            item.actions = Some(player_actions(&proxy).await);
        }
    })
    .await;
    item
}

pub async fn execute(cmd: Command) -> Result<ServiceReply> {
    let Ok(bus) = Connection::session().await else {
        return if matches!(cmd, Command::Capabilities {}) {
            Ok(ServiceReply::Unavailable { session_bus: false })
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
        Command::Capabilities {} => Ok(ServiceReply::Capabilities {
            session_bus: true,
            atspi: has("org.a11y.Bus"),
            portal: has("org.freedesktop.portal.Desktop"),
            screen_saver: crate::input::SCREEN_SAVERS
                .iter()
                .any(|(service, _)| has(service)),
            kwin: has("org.kde.KWin"),
            gnome_shell: has("org.gnome.Shell"),
            players: players.len(),
            file_manager: has("org.freedesktop.FileManager1"),
            notifications: has("org.freedesktop.Notifications"),
            tray: has("org.kde.StatusNotifierWatcher")
                || has("org.freedesktop.StatusNotifierWatcher"),
            power: has("org.freedesktop.PowerManagement"),
        }),
        Command::Players { actions } => {
            let bus = &bus;
            let dbus = &dbus;
            let total = players.len();
            let items = stream::iter(players.into_iter().take(32))
                .map(|id| async move { player_info(bus, dbus, &id, actions).await })
                .buffered(8)
                .collect::<Vec<_>>()
                .await;
            Ok(ServiceReply::Players {
                items,
                truncated: total > 32,
            })
        }
        Command::WaitPlayer {
            player: id,
            status,
            timeout_ms,
        } => {
            let ms = timeout_ms.unwrap_or(1500);
            if !(1..=10000).contains(&ms) {
                return Err("invalid_timeout");
            }
            if !players.contains(&id) {
                return Err("player_not_found");
            }
            let name = format!("{MPRIS}{id}");
            let expected = match status {
                Playback::Playing => "Playing",
                Playback::Paused => "Paused",
                Playback::Stopped => "Stopped",
            };
            timeout(Duration::from_millis(ms), async {
                let proxy = player(&bus, &dbus, &name)
                    .await
                    .map_err(|_| "player_unavailable")?;
                loop {
                    let status = proxy
                        .get_property::<String>("PlaybackStatus")
                        .await
                        .map_err(|_| "player_unavailable")?;
                    if status == expected {
                        if dbus
                            .get_name_owner(
                                name.as_str().try_into().map_err(|_| "player_unavailable")?,
                            )
                            .await
                            .map_err(|_| "player_unavailable")?
                            .as_str()
                            != proxy.destination().as_str()
                        {
                            return Err("player_unavailable");
                        }
                        return Ok(ServiceReply::Playback { player: id, status });
                    }
                    tokio::time::sleep(Duration::from_millis(80)).await;
                }
            })
            .await
            .map_err(|_| "condition_timeout")?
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
            if !allowed
                || (!matches!(action, MediaAction::Stop)
                    && !proxy
                        .get_property::<bool>(action.capability())
                        .await
                        .map_err(|_| "player_unavailable")?)
            {
                return Err("unsupported_action");
            }
            proxy
                .call::<_, _, ()>(action.method(), &())
                .await
                .map_err(|_| "outcome_unknown")?;
            Ok(ServiceReply::Sent { sent: true })
        }
        _ => Err("invalid_command"),
    }
}
