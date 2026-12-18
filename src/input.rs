use crate::{Command, Result};
use futures_util::StreamExt;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use zbus::{
    Connection, Proxy,
    zvariant::{OwnedObjectPath, OwnedValue, Value as Variant},
};

const SERVICE: &str = "org.freedesktop.portal.Desktop";
const PATH: &str = "/org/freedesktop/portal/desktop";
const REMOTE: &str = "org.freedesktop.portal.RemoteDesktop";
type Options<'a> = HashMap<&'a str, Variant<'a>>;
type Reply = HashMap<String, OwnedValue>;

pub const SCREEN_SAVERS: &[(&str, &[&str])] = &[
    (
        "org.freedesktop.ScreenSaver",
        &["/ScreenSaver", "/org/freedesktop/ScreenSaver"],
    ),
    ("org.gnome.ScreenSaver", &["/org/gnome/ScreenSaver"]),
    ("org.xfce.ScreenSaver", &["/org/xfce/ScreenSaver"]),
    ("org.mate.ScreenSaver", &["/org/mate/ScreenSaver"]),
    ("org.cinnamon.ScreenSaver", &["/org/cinnamon/ScreenSaver"]),
];

async fn locked(bus: &Connection) -> Option<bool> {
    let dbus = zbus::fdo::DBusProxy::new(bus).await.ok()?;
    let names = dbus.list_names().await.ok()?;
    let mut result = None;
    for &(service, paths) in SCREEN_SAVERS {
        if !names.iter().any(|name| name.as_str() == service) {
            continue;
        }
        // Avoid activating a second screen saver. A positive lock report takes precedence.
        let owner = dbus.get_name_owner(service.try_into().ok()?).await.ok()?;
        for &path in paths {
            match bus
                .call_method(Some(owner.as_str()), path, Some(service), "GetActive", &())
                .await
            {
                Ok(reply) => {
                    if reply.body().deserialize::<bool>().ok()? {
                        return Some(true);
                    }
                    result = Some(false);
                    break;
                }
                // Some services only implement Inhibit, or expose the other path.
                Err(zbus::Error::MethodError(name, ..))
                    if matches!(
                        name.as_str(),
                        "org.freedesktop.DBus.Error.UnknownMethod"
                            | "org.freedesktop.DBus.Error.UnknownObject"
                            | "org.freedesktop.DBus.Error.UnknownInterface"
                    ) =>
                {
                    continue;
                }
                Err(_) => return None,
            }
        }
    }
    result
}

pub async fn check_unlocked() -> Result<()> {
    let bus = Connection::session().await.map_err(|_| "no_session_bus")?;
    match locked(&bus).await {
        Some(false) => Ok(()),
        Some(true) => Err("locked"),
        None => Err("lock_state_unknown"),
    }
}

pub async fn status() -> Value {
    let Ok(bus) = Connection::session().await else {
        return json!({"session_bus":false});
    };
    let (lock, access, devices) = tokio::join!(
        locked(&bus),
        async {
            Proxy::new(&bus, "org.a11y.Bus", "/org/a11y/bus", "org.a11y.Status")
                .await
                .ok()?
                .get_property::<bool>("IsEnabled")
                .await
                .ok()
        },
        async {
            Proxy::new(&bus, SERVICE, PATH, REMOTE)
                .await
                .ok()?
                .get_property::<u32>("AvailableDeviceTypes")
                .await
                .ok()
        },
    );
    json!({"session_bus":true, "locked":lock, "atspi_enabled":access,
        "portal_device_mask":devices, "wayland_display":std::env::var_os("WAYLAND_DISPLAY").is_some()})
}

pub struct Session {
    portal: Proxy<'static>,
    handle: OwnedObjectPath,
    device: u32,
}

async fn request(
    portal: &Proxy<'_>,
    method: &str,
    handle: Option<&OwnedObjectPath>,
    device: u32,
) -> Result<Reply> {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let token = format!("ydodesk_{}", NEXT.fetch_add(1, Ordering::Relaxed));
    let bus = portal.connection();
    let sender = bus.unique_name().ok_or("no_session_bus")?.as_str();
    let sender = sender.trim_start_matches(':').replace('.', "_");
    let path = format!("{PATH}/request/{sender}/{token}");
    // Subscribe before issuing the call. A portal can respond before the method returns.
    let response = Proxy::new(
        bus,
        SERVICE,
        path.as_str(),
        "org.freedesktop.portal.Request",
    )
    .await
    .map_err(|_| "portal_unavailable")?;
    let mut signals = response
        .receive_signal("Response")
        .await
        .map_err(|_| "portal_unavailable")?;
    let mut options = Options::from([("handle_token", Variant::from(token.as_str()))]);
    let result: OwnedObjectPath = match handle {
        None => {
            options.insert("session_handle_token", Variant::from(token.as_str()));
            portal.call(method, &(options,)).await
        }
        Some(handle) if method == "SelectDevices" => {
            options.insert("types", Variant::from(device));
            portal.call(method, &(handle, options)).await
        }
        Some(handle) => portal.call(method, &(handle, "", options)).await,
    }
    .map_err(|_| "portal_unavailable")?;
    if result.as_str() != path {
        return Err("unsupported_portal");
    }
    let message = signals.next().await.ok_or("portal_closed")?;
    let (code, reply): (u32, Reply) = message.body().deserialize().map_err(|_| "portal_reply")?;
    if code != 0 {
        return Err("permission_denied");
    }
    Ok(reply)
}

impl Session {
    async fn start(device: u32) -> Result<Self> {
        let bus = Connection::session().await.map_err(|_| "no_session_bus")?;
        let portal = Proxy::new(&bus, SERVICE, PATH, REMOTE)
            .await
            .map_err(|_| "portal_unavailable")?;
        let mut reply = request(&portal, "CreateSession", None, device).await?;
        let path = String::try_from(reply.remove("session_handle").ok_or("portal_reply")?)
            .map_err(|_| "portal_reply")?;
        let handle = OwnedObjectPath::try_from(path).map_err(|_| "portal_reply")?;
        request(&portal, "SelectDevices", Some(&handle), device).await?;
        let mut reply = request(&portal, "Start", Some(&handle), device).await?;
        let granted = u32::try_from(reply.remove("devices").ok_or("portal_reply")?)
            .map_err(|_| "portal_reply")?;
        if granted & device != device {
            return Err("permission_denied");
        }
        Ok(Self {
            portal,
            handle,
            device,
        })
    }

    async fn emit(&self, event: Event) -> Result<()> {
        let empty = Options::new();
        let reply: zbus::Result<()> = match event {
            Event::Move(dx, dy) => {
                self.portal
                    .call("NotifyPointerMotion", &(&self.handle, empty, dx, dy))
                    .await
            }
            Event::Scroll(steps) => {
                self.portal
                    .call(
                        "NotifyPointerAxisDiscrete",
                        &(&self.handle, empty, 0u32, steps),
                    )
                    .await
            }
            Event::Press(method, codes) => {
                let mut pressed = Vec::new();
                let mut failed = false;
                for code in codes {
                    pressed.push(code);
                    let result: zbus::Result<()> = self
                        .portal
                        .call(method, &(&self.handle, &empty, code, 1u32))
                        .await;
                    if result.is_err() {
                        failed = true;
                        break;
                    }
                }
                for code in pressed.into_iter().rev() {
                    let result: zbus::Result<()> = self
                        .portal
                        .call(method, &(&self.handle, &empty, code, 0u32))
                        .await;
                    failed |= result.is_err();
                }
                if failed {
                    return Err("outcome_unknown");
                }
                Ok(())
            }
        };
        reply.map_err(|_| "outcome_unknown")
    }
}

enum Event {
    Move(f64, f64),
    Scroll(i32),
    Press(&'static str, Vec<i32>),
}

fn keysym(name: &str) -> Result<i32> {
    Ok(match name {
        "ctrl" => 0xffe3,
        "shift" => 0xffe1,
        "alt" => 0xffe9,
        "super" => 0xffeb,
        "enter" => 0xff0d,
        "tab" => 0xff09,
        "esc" | "escape" => 0xff1b,
        "space" => 0x20,
        "backspace" => 0xff08,
        "delete" => 0xffff,
        "left" => 0xff51,
        "up" => 0xff52,
        "right" => 0xff53,
        "down" => 0xff54,
        s if s.len() == 1 && s.as_bytes()[0].is_ascii_graphic() => i32::from(s.as_bytes()[0]),
        s if s.starts_with('f') => match s[1..].parse::<i32>() {
            Ok(n @ 1..=12) => 0xffbd + n,
            _ => return Err("invalid_key"),
        },
        _ => return Err("invalid_key"),
    })
}

pub async fn send(slot: &mut Option<Session>, cmd: Command) -> Result<Value> {
    let (device, event) = match cmd {
        Command::Key { chord } => {
            let keys = chord
                .to_ascii_lowercase()
                .split('+')
                .map(keysym)
                .collect::<Result<Vec<_>>>()?;
            if keys.len() > 5 {
                return Err("invalid_key");
            }
            (1, Event::Press("NotifyKeyboardKeysym", keys))
        }
        Command::Click { button } => {
            let code = match button.as_str() {
                "left" => 272,
                "right" => 273,
                "middle" => 274,
                _ => return Err("invalid_button"),
            };
            (2, Event::Press("NotifyPointerButton", vec![code]))
        }
        Command::Move { dx, dy } => (2, Event::Move(dx.into(), dy.into())),
        Command::Scroll { steps } => (2, Event::Scroll(steps)),
        _ => return Err("invalid_command"),
    };
    check_unlocked().await?;
    // Own the connection during injection. Cancellation or an error revokes it on drop.
    let session = match slot.take() {
        Some(s) if s.device == device => s,
        _ => Session::start(device).await?,
    };
    check_unlocked().await?;
    session.emit(event).await?;
    *slot = Some(session);
    Ok(json!({"sent":true}))
}
