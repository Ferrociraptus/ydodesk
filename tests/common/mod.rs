use serde_json::Value;
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, Command, Stdio};

pub fn binary() -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_ydodesk"));
    // Never let an integration test reach the user's session.
    cmd.env(
        "DBUS_SESSION_BUS_ADDRESS",
        "unix:path=/nonexistent/ydodesk-test",
    )
    .env_remove("WAYLAND_SOCKET")
    .env_remove("DISPLAY")
    .env_remove("XAUTHORITY")
    .env_remove("XDG_SESSION_TYPE")
    .env_remove("SWAYSOCK")
    .env_remove("YDODESK_WM")
    .env_remove("YDODESK_LOCKER")
    .env("XDG_CONFIG_HOME", "/nonexistent/ydodesk-test")
    .env_remove("YDODESK_INPUT")
    .env_remove("YDODESK_CAPTURE")
    .env_remove("XDG_RUNTIME_DIR")
    .env_remove("AT_SPI_BUS_ADDRESS")
    .env("WAYLAND_DISPLAY", "/nonexistent/ydodesk-test");
    cmd
}

pub struct Bus {
    pub address: String,
    daemon: Child,
}

impl Bus {
    pub fn new() -> Self {
        let mut daemon = Command::new("dbus-daemon")
            .args([
                "--config-file=tests/common/bus.conf",
                "--nofork",
                "--print-address=1",
            ])
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut address = String::new();
        BufReader::new(daemon.stdout.take().unwrap())
            .read_line(&mut address)
            .unwrap();
        assert!(address.starts_with("unix:"));
        Self {
            daemon,
            address: address.trim().to_owned(),
        }
    }

    pub async fn connect(&self) -> zbus::Connection {
        zbus::connection::Builder::address(self.address.as_str())
            .unwrap()
            .build()
            .await
            .unwrap()
    }

    pub fn run(&self, args: &[&str]) -> Value {
        self.pipe(args, "").pop().unwrap()
    }

    pub fn pipe(&self, args: &[&str], data: &str) -> Vec<Value> {
        let mut child = binary()
            .args(args)
            .env("DBUS_SESSION_BUS_ADDRESS", &self.address)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(data.as_bytes())
            .unwrap();
        let out = child.wait_with_output().unwrap();
        let rows: Vec<Value> = String::from_utf8(out.stdout)
            .unwrap()
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        assert_eq!(
            out.status.success(),
            rows.last().is_none_or(|v| v.get("error").is_none()),
            "{rows:?}"
        );
        rows
    }
}

impl Drop for Bus {
    fn drop(&mut self) {
        let _ = self.daemon.kill();
        let _ = self.daemon.wait();
    }
}

pub struct Lock(pub bool);

#[zbus::interface(name = "org.freedesktop.ScreenSaver")]
impl Lock {
    fn get_active(&self) -> bool {
        self.0
    }
}

pub async fn screen(conn: &zbus::Connection, locked: bool) {
    conn.request_name("org.freedesktop.ScreenSaver")
        .await
        .unwrap();
    conn.object_server()
        .at("/ScreenSaver", Lock(locked))
        .await
        .unwrap();
}
