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
        .any(|key| env::var_os(key).is_some())
        || env::var("XDG_SESSION_TYPE").is_ok_and(|v| v != "wayland")
        || env::var_os("YDODESK_NO_DISCOVERY").is_some()
    {
        return;
    }
    let uid = uid.as_raw();
    let dir = env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(format!("/run/user/{uid}")));
    let bus = dir.join("bus");
    let address = format!("unix:path={}", bus.display());
    if !owned_socket(&bus, uid)
        || env::var_os("DBUS_SESSION_BUS_ADDRESS").is_some_and(|s| s != address.as_str())
    {
        return;
    }
    if let Some(name) = candidate(&dir, uid) {
        let _ = std::process::Command::new("/proc/self/exe")
            .args(env::args_os().skip(1))
            .env("XDG_RUNTIME_DIR", dir)
            .env("WAYLAND_DISPLAY", name)
            .env("DBUS_SESSION_BUS_ADDRESS", address)
            .env("XDG_SESSION_TYPE", "wayland")
            .exec();
    }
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
    let _b = socket("wayland-3.lock");
    std::os::unix::fs::symlink(dir.path().join("wayland-3"), dir.path().join("wayland-1")).unwrap();
    assert_eq!(candidate(dir.path(), uid).as_deref(), Some("wayland-3"));
    assert!(candidate(dir.path(), uid + 1).is_none());
    let _c = socket("wayland-4");
    assert!(candidate(dir.path(), uid).is_none());
}
