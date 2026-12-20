//! Fill a stripped local session environment without mutating a running async process.
use std::env;
use std::os::unix::fs::{FileTypeExt, MetadataExt};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};

fn owned_socket(path: &Path, uid: u32) -> bool {
    path.symlink_metadata()
        .is_ok_and(|m| m.uid() == uid && m.file_type().is_socket())
}

fn candidate(dir: &Path, uid: u32) -> Option<String> {
    let meta = dir.symlink_metadata().ok()?;
    if !dir.is_absolute() || !meta.is_dir() || meta.uid() != uid || meta.mode() & 0o077 != 0 {
        return None;
    }
    let mut found = None;
    for item in dir.read_dir().ok()? {
        let entry = item.ok()?;
        let name = entry.file_name();
        let Some(suffix) = name.to_str().and_then(|s| s.strip_prefix("wayland-")) else {
            continue;
        };
        if !suffix.is_empty()
            && suffix.bytes().all(|b| b.is_ascii_digit())
            && owned_socket(&entry.path(), uid)
        {
            if found.is_some() {
                return None;
            }
            found = name.into_string().ok();
        }
    }
    found
}

pub fn discover() {
    if let Some(mut cmd) = prepare(|key| env::var_os(key)) {
        let _ = cmd.exec();
    }
}

fn prepare(get: impl Fn(&str) -> Option<std::ffi::OsString>) -> Option<std::process::Command> {
    use rustix::process::{geteuid, getuid};
    let uid = getuid();
    if uid.is_root()
        || uid != geteuid()
        || [
            "WAYLAND_DISPLAY",
            "WAYLAND_SOCKET",
            "SSH_CONNECTION",
            "SSH_TTY",
            "DISPLAY",
        ]
        .iter()
        .any(|key| get(key).is_some())
        || get("XDG_SESSION_TYPE").is_some_and(|v| v != "wayland")
        || get("YDODESK_NO_DISCOVERY").is_some()
    {
        return None;
    }
    let uid = uid.as_raw();
    let dir = get("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(format!("/run/user/{uid}")));
    let bus = dir.join("bus");
    let address = format!("unix:path={}", bus.display());
    if !owned_socket(&bus, uid)
        || get("DBUS_SESSION_BUS_ADDRESS").is_some_and(|s| s != address.as_str())
    {
        return None;
    }
    let name = candidate(&dir, uid)?;
    let mut cmd = std::process::Command::new("/proc/self/exe");
    cmd.arg0("ydodesk")
        .args(env::args_os().skip(1))
        .env("XDG_RUNTIME_DIR", dir)
        .env("WAYLAND_DISPLAY", name)
        .env("DBUS_SESSION_BUS_ADDRESS", address)
        .env("XDG_SESSION_TYPE", "wayland");
    Some(cmd)
}

// XCB applications need the credentials of this Wayland session's X server.
// Never import unrelated environment entries or override an explicit display.
pub async fn launch_display() -> Option<(String, PathBuf)> {
    if [
        "DISPLAY",
        "XAUTHORITY",
        "SSH_CONNECTION",
        "SSH_TTY",
        "YDODESK_NO_DISCOVERY",
    ]
    .iter()
    .any(|key| env::var_os(key).is_some())
    {
        return None;
    }
    let runtime = PathBuf::from(env::var_os("XDG_RUNTIME_DIR")?);
    let wayland = env::var("WAYLAND_DISPLAY").ok()?;
    let uid = rustix::process::getuid().as_raw();
    if candidate(&runtime, uid)? != wayland {
        return None;
    }
    let bus = zbus::Connection::session().await.ok()?;
    let manager = zbus::Proxy::new(
        &bus,
        "org.freedesktop.systemd1",
        "/org/freedesktop/systemd1",
        "org.freedesktop.systemd1.Manager",
    )
    .await
    .ok()?;
    let vars: Vec<String> = manager.get_property("Environment").await.ok()?;
    matching_display(&vars, &wayland, &runtime, uid)
}

fn matching_display(
    vars: &[String],
    wayland: &str,
    runtime: &Path,
    uid: u32,
) -> Option<(String, PathBuf)> {
    let value = |prefix: &str| vars.iter().find_map(|s| s.strip_prefix(prefix));
    if value("WAYLAND_DISPLAY=")? != wayland || Path::new(value("XDG_RUNTIME_DIR=")?) != runtime {
        return None;
    }
    let display = value("DISPLAY=")?;
    display.strip_prefix(':')?.parse::<u16>().ok()?;
    let authority = PathBuf::from(value("XAUTHORITY=")?);
    let meta = authority.symlink_metadata().ok()?;
    (authority.parent() == Some(runtime)
        && meta.is_file()
        && meta.uid() == uid
        && meta.mode() & 0o077 == 0)
        .then(|| (display.to_owned(), authority))
}

#[test]
fn private_socket_selection() {
    use std::os::unix::net::UnixListener;
    let dir = tempfile::Builder::new()
        .permissions(std::os::unix::fs::PermissionsExt::from_mode(0o700))
        .tempdir()
        .unwrap();
    let uid = rustix::process::getuid().as_raw();
    let socket = |name| UnixListener::bind(dir.path().join(name)).unwrap();
    let _a = socket("wayland-3");
    let _bus = socket("bus");
    let env = |key: &str| (key == "XDG_RUNTIME_DIR").then(|| dir.path().as_os_str().to_owned());
    assert!(prepare(env).is_some());
    for key in [
        "SSH_CONNECTION",
        "XDG_SESSION_TYPE",
        "YDODESK_NO_DISCOVERY",
        "DBUS_SESSION_BUS_ADDRESS",
    ] {
        assert!(
            prepare(|k| if k == key {
                Some("other".into())
            } else {
                env(k)
            })
            .is_none()
        );
    }
    let _b = socket("wayland-3.lock");
    std::os::unix::fs::symlink(dir.path().join("wayland-3"), dir.path().join("wayland-1")).unwrap();
    assert_eq!(candidate(dir.path(), uid).as_deref(), Some("wayland-3"));
    assert!(candidate(dir.path(), uid + 1).is_none());
    let _c = socket("wayland-4");
    assert!(candidate(dir.path(), uid).is_none());
}
