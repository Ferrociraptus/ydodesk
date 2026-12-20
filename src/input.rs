use crate::Result;
pub mod grants;
pub mod stream;
use futures_util::StreamExt;
use serde::Serialize;

#[derive(Serialize)]
pub struct InputReceipt {
    pub sent: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub backend: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub verified: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub end: Option<[i32; 2]>,
}

#[derive(Serialize)]
pub struct SessionStatus {
    session_bus: bool,
    #[serde(flatten)]
    details: Option<SessionDetails>,
}
#[derive(Serialize)]
struct SessionDetails {
    locked: Option<bool>,
    atspi_enabled: Option<bool>,
    portal_versions: PortalVersions,
    input_backend: Option<&'static str>,
    local_x11: bool,
    portal_device_mask: Option<u32>,
    wayland_display: bool,
}
#[derive(Serialize)]
struct PortalVersions {
    remote_desktop: Option<u32>,
    screenshot: Option<u32>,
    screencast: Option<u32>,
}

#[derive(Serialize, Default)]
pub struct SessionInfo {
    open: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    requested: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    granted: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    restore_requested: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    saved: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    backend: Option<&'static str>,
}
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

const LOCK_PATH: &str = "/org/ydodesk/Lock";
const LOCK_INTERFACE: &str = "org.ydodesk.Lock";

// A session bus may be shared by multiple displays. Scope the supervisor
// to this Wayland socket, including across compositor restarts.
fn locker_name() -> Option<String> {
    use std::os::unix::fs::{FileTypeExt, MetadataExt};
    if std::env::var("YDODESK_LOCKER").as_deref() != Ok("swaylock")
        || std::env::var_os("WAYLAND_SOCKET").is_some()
    {
        return None;
    }
    let path = std::path::PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR")?)
        .join(std::env::var_os("WAYLAND_DISPLAY")?);
    let meta = path.metadata().ok()?;
    meta.file_type()
        .is_socket()
        .then(|| format!("org.ydodesk.Lock.d{}_{}", meta.dev(), meta.ino()))
}

#[derive(Default)]
struct Locker(std::sync::Arc<std::sync::atomic::AtomicBool>);

#[zbus::interface(name = "org.ydodesk.Lock")]
impl Locker {
    fn get_active(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }

    async fn lock(&self) -> bool {
        if self.0.swap(true, Ordering::SeqCst) {
            return false;
        }
        let active = self.0.clone();
        let (ready, rx) = tokio::sync::oneshot::channel();
        tokio::task::spawn_blocking(move || {
            use std::io::Read;
            // Disable configuration that could daemonize the locker. Stay
            // blocked on launch failure, crash, or loss of the ready signal.
            let Ok(mut child) = std::process::Command::new("swaylock")
                .args(["--config", "/dev/null", "--ready-fd", "1"])
                .stdout(std::process::Stdio::piped())
                .spawn()
            else {
                return;
            };
            let mut byte = [0];
            let confirmed =
                child.stdout.take().unwrap().read_exact(&mut byte).is_ok() && byte == *b"\n";
            let _ = ready.send(confirmed);
            if child.wait().is_ok_and(|s| s.success()) && confirmed {
                active.store(false, Ordering::SeqCst);
            }
        });
        rx.await.unwrap_or(false)
    }
}

pub async fn serve_locker() -> Result<()> {
    let name = locker_name().ok_or("wayland_unavailable")?;
    let bus = zbus::connection::Builder::session()
        .map_err(|_| "no_session_bus")?
        .name(name.as_str())
        .map_err(|_| "invalid_name")?
        .serve_at(LOCK_PATH, Locker::default())
        .map_err(|_| "locker_unavailable")?
        .build()
        .await
        .map_err(|_| "locker_unavailable")?;
    let mut messages = zbus::MessageStream::from(&bus);
    let mut tick = tokio::time::interval(std::time::Duration::from_secs(1));
    loop {
        tokio::select! {
            _ = tick.tick() => if locker_name().as_ref() != Some(&name) { return Ok(()); },
            message = messages.next() => if !matches!(message, Some(Ok(_))) { return Ok(()); },
        }
    }
}

pub async fn lock_screen() -> Result<()> {
    let bus = Connection::session().await.map_err(|_| "no_session_bus")?;
    let name = locker_name().ok_or("wayland_unavailable")?;
    let proxy = Proxy::new(&bus, name, LOCK_PATH, LOCK_INTERFACE)
        .await
        .map_err(|_| "locker_unavailable")?;
    match tokio::time::timeout(
        std::time::Duration::from_secs(8),
        proxy.call::<_, _, bool>("Lock", &()),
    )
    .await
    {
        Ok(Ok(true)) => Ok(()),
        _ => Err("lock_unconfirmed"),
    }
}

async fn locked(bus: &Connection) -> Option<bool> {
    let dbus = zbus::fdo::DBusProxy::new(bus).await.ok()?;
    let names = dbus.list_names().await.ok()?;
    let mut result = None;
    if std::env::var_os("YDODESK_LOCKER").is_some() {
        let name = locker_name()?;
        let owner = dbus
            .get_name_owner(name.as_str().try_into().ok()?)
            .await
            .ok()?;
        let active = bus
            .call_method(
                Some(owner.as_str()),
                LOCK_PATH,
                Some(LOCK_INTERFACE),
                "GetActive",
                &(),
            )
            .await
            .ok()?
            .body()
            .deserialize::<bool>()
            .ok()?;
        if active {
            return Some(true);
        }
        result = Some(false);
    }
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
    // Headless GNOME can run without a screen saver. Only trust the live Shell
    // owner and a definite session mode. Never override a saver error or lock.
    if result.is_none() && names.iter().any(|name| name.as_str() == "org.gnome.Shell") {
        let owner = dbus
            .get_name_owner("org.gnome.Shell".try_into().ok()?)
            .await
            .ok()?;
        return crate::wm::shell_lock(bus, owner.as_str()).await;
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

pub async fn status() -> SessionStatus {
    let Ok(bus) = Connection::session().await else {
        return SessionStatus {
            session_bus: false,
            details: None,
        };
    };
    let version = async |interface: &'static str| {
        Proxy::new(&bus, SERVICE, PATH, interface)
            .await
            .ok()?
            .get_property::<u32>("version")
            .await
            .ok()
    };
    let (lock, access, devices, remote, screenshot, screencast) = tokio::join!(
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
        version(REMOTE),
        version("org.freedesktop.portal.Screenshot"),
        version("org.freedesktop.portal.ScreenCast"),
    );
    SessionStatus {
        session_bus: true,
        details: Some(SessionDetails {
            locked: lock,
            atspi_enabled: access,
            portal_versions: PortalVersions {
                remote_desktop: remote,
                screenshot,
                screencast,
            },
            input_backend: backend().ok(),
            local_x11: crate::x11::local(),
            portal_device_mask: devices,
            wayland_display: std::env::var_os("WAYLAND_DISPLAY").is_some(),
        }),
    }
}

pub struct Session {
    saved: bool,
    restoring: bool,
    device: u32,
    granted: u32,
    transport: Transport,
}

enum Transport {
    X11(Box<x11::X11InputDevices>),
    Guarded(Endpoint),
    Wayland(native::Devices),
}

mod kwin;
#[derive(Clone)]
enum Endpoint {
    Portal(Portal),
    KWin(std::sync::Arc<kwin::Devices>),
}
#[derive(Clone)]
struct Portal {
    portal: Proxy<'static>,
    handle: OwnedObjectPath,
}

#[derive(Debug, Clone, Copy, clap::ValueEnum, serde::Deserialize, rmcp::schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
#[serde(rename_all = "lowercase")]
pub enum Devices {
    Keyboard,
    Pointer,
    Both,
    Close,
}

pub async fn configure(slot: &mut Option<Session>, devices: Devices) -> Result<SessionInfo> {
    let device = match devices {
        Devices::Keyboard => 1,
        Devices::Pointer => 2,
        Devices::Both => 3,
        Devices::Close => {
            // Dedicated portal connections have no other users. Disconnecting ends the grant.
            slot.take();
            return Ok(SessionInfo::default());
        }
    };
    check_unlocked().await?;
    let session = match slot.take() {
        Some(s) if s.device == device => s,
        _ => Session::start(device, false).await?,
    };
    check_unlocked().await?;
    let answer = SessionInfo {
        open: true,
        requested: Some(device),
        granted: Some(session.granted),
        restore_requested: session.restoring.then_some(true),
        saved: session.restoring.then_some(session.saved),
        backend: match &session.transport {
            Transport::Wayland(_) => Some("wayland"),
            Transport::X11(_) => Some("x11"),
            Transport::Guarded(Endpoint::Portal(_)) => None,
            Transport::Guarded(Endpoint::KWin(_)) => Some("kwin"),
        },
    };
    *slot = Some(session);
    Ok(answer)
}

async fn request(
    portal: &Proxy<'_>,
    method: &str,
    handle: Option<&OwnedObjectPath>,
    device: u32,
    persistence: Option<Option<&str>>,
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
        None if method == "Screenshot" => {
            options.insert("interactive", Variant::from(true));
            portal.call(method, &("", options)).await
        }
        None => {
            options.insert("session_handle_token", Variant::from(token.as_str()));
            portal.call(method, &(options,)).await
        }
        Some(handle) if method == "SelectSources" => {
            options.insert("types", Variant::from(1u32));
            options.insert("multiple", Variant::from(false));
            portal.call(method, &(handle, options)).await
        }
        Some(handle) if method == "SelectDevices" => {
            options.insert("types", Variant::from(device));
            if let Some(token) = persistence {
                options.insert("persist_mode", Variant::from(2u32));
                if let Some(token) = token {
                    options.insert("restore_token", Variant::from(token));
                }
            }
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
    match code {
        0 => Ok(reply),
        1 => Err("permission_denied"),
        2 => Err("portal_failed"),
        _ => Err("portal_reply"),
    }
}

pub async fn screenshot() -> Result<String> {
    check_unlocked().await?;
    let bus = Connection::session().await.map_err(|_| "no_session_bus")?;
    let portal = Proxy::new(&bus, SERVICE, PATH, "org.freedesktop.portal.Screenshot")
        .await
        .map_err(|_| "portal_unavailable")?;
    let mut reply = request(&portal, "Screenshot", None, 0, None).await?;
    check_unlocked().await?;
    let uri =
        String::try_from(reply.remove("uri").ok_or("portal_reply")?).map_err(|_| "portal_reply")?;
    let local = uri
        .strip_prefix("file://")
        .filter(|p| p.starts_with('/') && !p.contains(['?', '#']))
        .ok_or("unsupported_uri")?;
    Ok(percent_encoding::percent_decode_str(local)
        .decode_utf8()
        .map_err(|_| "unsupported_uri")?
        .into_owned())
}

const CONFIG: &str = "invalid_input_config";

fn preference() -> Result<std::path::PathBuf> {
    let dir = std::env::var_os("XDG_CONFIG_HOME")
        .map(std::path::PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".config")))
        .filter(|p| p.is_absolute())
        .ok_or(CONFIG)?;
    Ok(dir.join("ydodesk/input-backend"))
}

pub fn save_backend(name: &str) -> Result<()> {
    use std::io::Write;
    let path = preference()?;
    let parent = path.parent().ok_or(CONFIG)?;
    std::fs::create_dir_all(parent).map_err(|_| CONFIG)?;
    let mut temp = tempfile::NamedTempFile::new_in(parent).map_err(|_| CONFIG)?;
    writeln!(temp, "{name}").map_err(|_| CONFIG)?;
    temp.persist(path).map_err(|_| CONFIG)?;
    Ok(())
}

fn backend() -> Result<&'static str> {
    use std::os::unix::fs::MetadataExt;
    match std::env::var("YDODESK_INPUT").as_deref() {
        Ok("kwin") => return Ok("kwin"),
        Ok("portal") => return Ok("portal"),
        Ok("wayland") => return Ok("wayland"),
        Ok("x11") => return Ok("x11"),
        Err(std::env::VarError::NotPresent) => (),
        _ => return Err("invalid_input_backend"),
    }
    let Ok(path) = preference() else {
        return Ok("portal");
    };
    let meta = match path.symlink_metadata() {
        Ok(meta) => meta,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok("portal"),
        Err(_) => return Err(CONFIG),
    };
    if !meta.is_file()
        || meta.uid() != rustix::process::getuid().as_raw()
        || meta.mode() & 0o022 != 0
        || meta.len() > 32
    {
        return Err(CONFIG);
    }
    match std::fs::read_to_string(path).map_err(|_| CONFIG)?.trim() {
        "kwin" => Ok("kwin"),
        "portal" => Ok("portal"),
        _ => Err(CONFIG),
    }
}

impl Session {
    async fn start(device: u32, remember: bool) -> Result<Self> {
        match backend()? {
            "kwin" if !remember => {
                return Ok(Self {
                    saved: false,
                    restoring: false,
                    device,
                    granted: device,
                    transport: Transport::Guarded(Endpoint::KWin(std::sync::Arc::new(
                        kwin::Devices::open(device).await?,
                    ))),
                });
            }
            "x11" if !remember => {
                let devices = tokio::task::spawn_blocking(x11::X11InputDevices::open)
                    .await
                    .map_err(|_| crate::x11::BAD)??;
                return Ok(Self {
                    saved: false,
                    restoring: false,
                    device,
                    granted: device,
                    transport: Transport::X11(Box::new(devices)),
                });
            }
            "wayland" => {
                if remember {
                    return Err("unsupported_portal");
                }
                return Ok(Self {
                    saved: false,
                    restoring: false,
                    device,
                    granted: device,
                    transport: Transport::Wayland(native::Devices::open(device).await?),
                });
            }
            "portal" => (),
            _ => return Err("unsupported_portal"),
        }
        let bus = Connection::session().await.map_err(|_| "no_session_bus")?;
        let portal = Proxy::new(&bus, SERVICE, PATH, REMOTE)
            .await
            .map_err(|_| "portal_unavailable")?;
        let supported = portal
            .get_property::<u32>("version")
            .await
            .unwrap_or_default()
            >= 2;
        if remember && !supported {
            return Err("unsupported_portal");
        }
        let (store, token) = if supported {
            match grants::Store::open(device) {
                Ok(store) => match store.secret("lookup", None).await {
                    Ok(t) if remember || t.is_some() => (Some(store), t),
                    Err(e) if remember => return Err(e),
                    _ => (None, None),
                },
                Err(e) if remember || e == "permission_busy" => return Err(e),
                _ => (None, None),
            }
        } else {
            (None, None)
        };
        let mut reply = request(&portal, "CreateSession", None, device, None).await?;
        let path = String::try_from(reply.remove("session_handle").ok_or("portal_reply")?)
            .map_err(|_| "portal_reply")?;
        let handle = OwnedObjectPath::try_from(path).map_err(|_| "portal_reply")?;
        if let Some(s) = &store
            && token.is_some()
        {
            s.secret("clear", None).await?;
        }
        request(
            &portal,
            "SelectDevices",
            Some(&handle),
            device,
            store.as_ref().map(|_| token.as_deref()),
        )
        .await?;
        let mut reply = request(&portal, "Start", Some(&handle), device, None).await?;
        let granted = u32::try_from(reply.remove("devices").ok_or("portal_reply")?)
            .map_err(|_| "portal_reply")?;
        if granted & device != device {
            return Err("permission_denied");
        }
        check_unlocked().await?;
        let saved = if let Some(store) = store
            && let Some(next) = reply
                .remove("restore_token")
                .and_then(|v| String::try_from(v).ok())
            && !next.is_empty()
            && next.len() <= 4096
        {
            store.secret("store", Some(&next)).await.is_ok()
        } else {
            false
        };
        Ok(Self {
            saved,
            restoring: token.is_some(),
            transport: Transport::Guarded(Endpoint::Portal(Portal { portal, handle })),
            device,
            granted,
        })
    }
}

impl Endpoint {
    async fn edge(&self, method: &str, code: i32, down: bool) -> Result<()> {
        let p = match self {
            Self::KWin(k) => return k.edge(method, code, down),
            Self::Portal(p) => p,
        };
        p.portal
            .call(method, &(&p.handle, Options::new(), code, u32::from(down)))
            .await
            .map_err(|_| "outcome_unknown")
    }

    async fn emit(
        &self,
        event: Event,
        origin: Option<(i32, i32)>,
        held: &mut Vec<(&'static str, i32)>,
    ) -> Result<()> {
        match event {
            Event::Pause(ms) => tokio::time::sleep(std::time::Duration::from_millis(ms)).await,
            Event::Edge(method, code, down) => {
                if down {
                    held.push((method, code));
                }
                self.edge(method, code, down).await?;
                if down && method != plan::KEY && matches!(self, Self::KWin(_)) {
                    tokio::time::sleep(std::time::Duration::from_millis(32)).await;
                }
                if !down {
                    held.retain(|pair| *pair != (method, code));
                }
            }
            Event::Move(x, y, ms) => {
                let absolute = origin.is_some();
                let origin = origin.unwrap_or_default();
                let (dx, dy) = (
                    f64::from(x) - f64::from(origin.0),
                    f64::from(y) - f64::from(origin.1),
                );
                let steps = ms.div_ceil(16).max(1);
                let start = tokio::time::Instant::now();
                let mut last = 0.0;
                for i in 1..=steps {
                    if ms > 0 {
                        tokio::time::sleep_until(
                            start + std::time::Duration::from_millis(i * ms / steps),
                        )
                        .await;
                        if i % 16 == 0 {
                            crate::agent::guard().await?;
                            check_unlocked().await?;
                        }
                    }
                    // Smoothstep, using cumulative differences to preserve the total distance.
                    let t = i as f64 / steps as f64;
                    let fraction = t * t * (3.0 - 2.0 * t);
                    let d = fraction - last;
                    match self {
                        Self::Portal(p) => p
                            .portal
                            .call::<_, _, ()>(
                                "NotifyPointerMotion",
                                &(&p.handle, Options::new(), dx * d, dy * d),
                            )
                            .await
                            .map_err(|_| "outcome_unknown")?,
                        Self::KWin(k) if absolute => k.motion(
                            f64::from(origin.0) + dx * fraction,
                            f64::from(origin.1) + dy * fraction,
                            true,
                        )?,
                        Self::KWin(k) => k.motion(dx * d, dy * d, false)?,
                    }
                    last = fraction;
                }
            }
            Event::Scroll(axis, steps) => match self {
                Self::Portal(p) => p
                    .portal
                    .call::<_, _, ()>(
                        "NotifyPointerAxisDiscrete",
                        &(&p.handle, Options::new(), axis, steps),
                    )
                    .await
                    .map_err(|_| "outcome_unknown")?,
                Self::KWin(k) => k.scroll(axis, steps)?,
            },
        }
        Ok(())
    }
}

mod native;
mod plan;
mod x11;
pub(crate) use plan::{InputRequest, KeyboardCommand, PointerCommand, Step};
pub use plan::{Motion, Sequence, parse_sequence};

#[derive(Clone, Copy)]
enum Event {
    Move(i32, i32, u64),
    Scroll(u32, i32),
    Edge(&'static str, i32, bool),
    Pause(u64),
}

pub(crate) async fn cursor() -> Result<(i32, i32)> {
    let v = crate::wm::DesktopBackendDispatcher::detect()
        .await?
        .pointer()
        .await?;
    Ok((v.x.round() as i32, v.y.round() as i32))
}

fn keysym(name: &str) -> Result<i32> {
    Ok(match name {
        "ctrl" | "lctrl" | "l_ctrl" | "control" | "ctrl_l" | "control_l" => 0xffe3,
        "rctrl" | "r_ctrl" | "ctrl_r" | "control_r" => 0xffe4,
        "shift" | "shift_l" => 0xffe1,
        "shift_r" => 0xffe2,
        "caps_lock" | "capslock" => 0xffe5,
        "alt" | "alt_l" => 0xffe9,
        "alt_r" => 0xffea,
        "meta" | "command" | "windows" | "logo" | "super" | "super_l" | "win" | "win_l"
        | "winleft" => 0xffeb,
        "super_r" | "win_r" | "winright" => 0xffec,
        "enter" | "return" => 0xff0d,
        "tab" => 0xff09,
        "esc" | "escape" => 0xff1b,
        "space" => 0x20,
        "backspace" => 0xff08,
        "delete" => 0xffff,
        "home" => 0xff50,
        "end" => 0xff57,
        "pageup" => 0xff55,
        "pagedown" => 0xff56,
        "insert" => 0xff63,
        "plus" => 0x2b,
        "left" | "left_arrow" => 0xff51,
        "up" | "up_arrow" => 0xff52,
        "right" | "right_arrow" => 0xff53,
        "down" | "down_arrow" => 0xff54,
        s if s.len() == 1 && s.as_bytes()[0].is_ascii_graphic() => i32::from(s.as_bytes()[0]),
        s if s.starts_with('f') => match s[1..].parse::<i32>() {
            Ok(n @ 1..=35) => 0xffbd + n,
            _ => return Err("invalid_key"),
        },
        _ => return Err("invalid_key"),
    })
}

// A cancelled MCP call can drop the future while a button is held.
// Keep the portal connection alive for a best-effort release on cancellation.
struct Pressed<'a>(&'a Endpoint, Vec<(&'static str, i32)>);
impl Drop for Pressed<'_> {
    fn drop(&mut self) {
        if !self.1.is_empty() {
            let portal = self.0.clone();
            let edges = std::mem::take(&mut self.1);
            tokio::spawn(async move {
                for (method, code) in edges.into_iter().rev() {
                    let _ = portal.edge(method, code, false).await;
                }
            });
        }
    }
}

pub(crate) fn validate(request: InputRequest) -> Result<()> {
    plan::Plan::build(request).map(|_| ())
}

pub async fn send(slot: &mut Option<Session>, cmd: InputRequest) -> Result<InputReceipt> {
    let plan = plan::Plan::build(cmd)?;
    crate::agent::guard().await?;
    check_unlocked().await?;
    let session = match slot.take() {
        Some(s) if s.device & plan.device == plan.device => s,
        _ => Session::start(plan.device, false).await?,
    };
    check_unlocked().await?;
    let portal = match &session.transport {
        Transport::X11(devices) => {
            let reply = devices.send(plan).await?;
            *slot = Some(session);
            return Ok(reply);
        }
        Transport::Wayland(devices) => {
            let reply = devices.send(plan).await?;
            *slot = Some(session);
            return Ok(reply);
        }
        Transport::Guarded(portal) => portal,
    };
    let backend = if let Endpoint::KWin(k) = portal {
        k.validate(&plan.events)?;
        Some("kwin")
    } else {
        None
    };
    let origin = if plan.target.is_some() {
        Some(cursor().await?)
    } else {
        None
    };
    let mut held = Pressed(portal, Vec::new());
    let mut recheck = false;
    for (i, event) in plan.events.into_iter().enumerate() {
        let result = async {
            // A short timer injects nothing. Always recheck before the next edge.
            if !matches!(event, Event::Pause(0..=80)) {
                crate::agent::guard().await?;
            }
            if recheck || (i > 0 && i % 32 == 0) {
                check_unlocked().await?;
            }
            recheck = matches!(event, Event::Pause(_));
            portal.emit(event, origin, &mut held.1).await
        }
        .await;
        if let Err(error) = result {
            let mut released = true;
            while let Some(&(method, code)) = held.1.last() {
                released &= portal.edge(method, code, false).await.is_ok();
                held.1.pop();
            }
            drop(held);
            if error == "target_lost" && released {
                check_unlocked().await?;
                *slot = Some(session);
                return Err(error);
            }
            return Err("outcome_unknown");
        }
    }
    drop(held);
    if let Endpoint::KWin(k) = portal {
        k.drain().await?;
    }
    if let Some(target) = plan.target {
        for delay in [0, 40, 120] {
            tokio::time::sleep(std::time::Duration::from_millis(delay)).await;
            if cursor().await.ok() == Some(target) {
                *slot = Some(session);
                return Ok(InputReceipt {
                    sent: true,
                    verified: Some(true),
                    backend,
                    end: None,
                });
            }
        }
        return Err("outcome_unknown");
    }
    *slot = Some(session);
    Ok(InputReceipt {
        sent: true,
        verified: None,
        backend,
        end: None,
    })
}
