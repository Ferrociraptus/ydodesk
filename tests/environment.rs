use std::io::{BufRead, BufReader};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixListener;
use std::process::{Command, Stdio};

#[test]
fn stripped_session_uses_only_its_private_runtime() {
    let dir = tempfile::Builder::new()
        .permissions(std::fs::Permissions::from_mode(0o700))
        .tempdir()
        .unwrap();
    let address = format!("unix:path={}/bus", dir.path().display());
    let mut daemon = Command::new("dbus-daemon")
        .args([
            "--config-file=tests/common/bus.conf",
            "--nofork",
            "--print-address=1",
            "--address",
            &address,
        ])
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut actual = String::new();
    BufReader::new(daemon.stdout.take().unwrap())
        .read_line(&mut actual)
        .unwrap();
    let _socket = UnixListener::bind(dir.path().join("wayland-7")).unwrap();
    let run = |skip: bool| {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_ydodesk"));
        cmd.env_clear().env("XDG_RUNTIME_DIR", dir.path());
        if let Some(profile) = std::env::var_os("LLVM_PROFILE_FILE") {
            cmd.env("LLVM_PROFILE_FILE", profile);
        }
        if skip {
            cmd.env("YDODESK_NO_DISCOVERY", "1");
        }
        let out = cmd.arg("status").output().unwrap();
        serde_json::from_slice::<serde_json::Value>(&out.stdout).unwrap()
    };
    let found = run(false);
    let skipped = run(true);
    let _ = daemon.kill();
    daemon.wait().unwrap();
    assert_eq!(found["wayland_display"], true, "{found}");
    assert_ne!(skipped["wayland_display"], true);
}
