use super::{Bus, screen};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use zbus::{
    Connection,
    message::Header,
    zvariant::{ObjectPath, OwnedObjectPath, OwnedValue, Value},
};

type Options = HashMap<String, OwnedValue>;
const SESSION: &str = "/org/freedesktop/portal/desktop/session/test";

#[test]
fn locker_is_display_scoped_and_fails_closed() {
    let bus = Bus::new();
    let dir = tempfile::tempdir().unwrap();
    let socket = |name| std::os::unix::net::UnixListener::bind(dir.path().join(name)).unwrap();
    let _first = socket("wayland-0");
    let _second = socket("wayland-1");
    std::os::unix::fs::symlink("/bin/false", dir.path().join("swaylock")).unwrap();
    let command = |display: &str, action: &str| {
        let mut cmd = super::binary();
        cmd.env("DBUS_SESSION_BUS_ADDRESS", &bus.address)
            .env("XDG_RUNTIME_DIR", dir.path())
            .env("YDODESK_LOCKER", "swaylock")
            .env("WAYLAND_DISPLAY", display)
            .env("PATH", dir.path())
            .arg(action);
        cmd
    };
    let call = |display, action| {
        serde_json::from_slice::<serde_json::Value>(
            &command(display, action).output().unwrap().stdout,
        )
        .unwrap()
    };
    assert_eq!(
        call("absent", "swaylock-service")["error"],
        "wayland_unavailable"
    );
    let mut service = command("wayland-0", "swaylock-service").spawn().unwrap();
    for _ in 0..50 {
        if call("wayland-0", "status")["locked"] == false {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert_eq!(call("wayland-0", "status")["locked"], false);
    let unconfigured = command("wayland-0", "status")
        .env_remove("YDODESK_LOCKER")
        .output()
        .unwrap();
    assert!(
        serde_json::from_slice::<serde_json::Value>(&unconfigured.stdout).unwrap()["locked"]
            .is_null()
    );
    assert!(call("wayland-1", "status")["locked"].is_null());
    for _ in 0..2 {
        assert_eq!(call("wayland-0", "swaylock")["error"], "lock_unconfirmed");
        assert_eq!(call("wayland-0", "status")["locked"], true);
    }
    assert_eq!(
        bus.pipe(&["batch", "--control"], r#"{"cmd":"swaylock-service"}"#)[0]["error"],
        "invalid_command"
    );
    drop(bus);
    for _ in 0..100 {
        if let Some(status) = service.try_wait().unwrap() {
            assert!(status.success());
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    service.kill().unwrap();
    service.wait().unwrap();
    panic!("locker survived the session bus");
}

struct Xfce;
#[zbus::interface(name = "org.xfce.ScreenSaver")]
impl Xfce {
    fn get_active(&self) -> bool {
        false
    }
}

struct Mate;
#[zbus::interface(name = "org.mate.ScreenSaver")]
impl Mate {
    fn get_active(&self) -> bool {
        false
    }
}

struct Cinnamon;
#[zbus::interface(name = "org.cinnamon.ScreenSaver")]
impl Cinnamon {
    fn get_active(&self) -> bool {
        true
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn discover_screen_savers_without_desktop_environment_variables() {
    let bus = Bus::new();
    let conn = bus.connect().await;
    let server = conn.object_server();
    server.at("/org/xfce/ScreenSaver", Xfce).await.unwrap();
    server.at("/org/mate/ScreenSaver", Mate).await.unwrap();
    server
        .at("/org/cinnamon/ScreenSaver", Cinnamon)
        .await
        .unwrap();
    for service in [
        "org.xfce.ScreenSaver",
        "org.mate.ScreenSaver",
        "org.cinnamon.ScreenSaver",
    ] {
        conn.request_name(service).await.unwrap();
        assert_eq!(bus.run(&["capabilities"])["screen_saver"], true);
        assert_eq!(
            bus.run(&["status"])["locked"],
            service == "org.cinnamon.ScreenSaver"
        );
        conn.release_name(service).await.unwrap();
    }
    screen(&conn, false).await;
    conn.request_name("org.cinnamon.ScreenSaver").await.unwrap();
    assert_eq!(bus.run(&["read", "fake"])["error"], "locked");
}

#[derive(Clone, Default)]
pub(super) struct Portal {
    log: Arc<Mutex<Vec<String>>>,
    response_code: u32,
}

impl Portal {
    pub(super) async fn respond(
        &self,
        bus: &Connection,
        header: Header<'_>,
        options: Options,
        data: HashMap<&str, Value<'_>>,
    ) -> OwnedObjectPath {
        let sender = header.sender().unwrap().as_str();
        let token = <&str>::try_from(&options["handle_token"]).unwrap();
        let path = OwnedObjectPath::try_from(format!(
            "/org/freedesktop/portal/desktop/request/{}/{}",
            sender[1..].replace('.', "_"),
            token
        ))
        .unwrap();
        bus.emit_signal(
            Some(sender),
            &path,
            "org.freedesktop.portal.Request",
            "Response",
            &(self.response_code, data),
        )
        .await
        .unwrap();
        path
    }
    fn record(&self, line: String) {
        self.log.lock().unwrap().push(line);
    }
}

#[zbus::interface(name = "org.freedesktop.portal.RemoteDesktop")]
impl Portal {
    #[zbus(property, name = "version")]
    fn version(&self) -> u32 {
        2
    }

    #[zbus(property)]
    fn available_device_types(&self) -> u32 {
        3
    }
    async fn create_session(
        &self,
        options: Options,
        #[zbus(connection)] bus: &Connection,
        #[zbus(header)] header: Header<'_>,
    ) -> OwnedObjectPath {
        self.respond(
            bus,
            header,
            options,
            HashMap::from([("session_handle", Value::from(SESSION))]),
        )
        .await
    }
    async fn select_devices(
        &self,
        handle: ObjectPath<'_>,
        options: Options,
        #[zbus(connection)] bus: &Connection,
        #[zbus(header)] header: Header<'_>,
    ) -> OwnedObjectPath {
        assert_eq!(handle.as_str(), SESSION);
        if let Some(mode) = options.get("persist_mode") {
            assert_eq!(u32::try_from(mode).unwrap(), 2);
            if let Some(token) = options.get("restore_token") {
                self.record(<&str>::try_from(token).unwrap().to_owned());
            }
        }
        self.record(format!(
            "select:{}",
            u32::try_from(&options["types"]).unwrap()
        ));
        self.respond(bus, header, options, HashMap::new()).await
    }
    async fn start(
        &self,
        handle: ObjectPath<'_>,
        parent: &str,
        options: Options,
        #[zbus(connection)] bus: &Connection,
        #[zbus(header)] header: Header<'_>,
    ) -> OwnedObjectPath {
        assert_eq!(handle.as_str(), SESSION);
        assert!(parent.is_empty());
        let next = if self
            .log
            .lock()
            .unwrap()
            .iter()
            .any(|v| v == "fixture-first")
        {
            "fixture-next"
        } else {
            "fixture-first"
        };
        self.respond(
            bus,
            header,
            options,
            HashMap::from([
                ("devices", Value::from(3u32)),
                ("restore_token", Value::from(next)),
            ]),
        )
        .await
    }
    fn notify_keyboard_keysym(
        &self,
        _handle: ObjectPath<'_>,
        _options: Options,
        code: i32,
        state: u32,
    ) -> zbus::fdo::Result<()> {
        self.record(format!("key:{code}:{state}"));
        if code == 120 && state == 1 {
            return Err(zbus::fdo::Error::Failed("test".into()));
        }
        Ok(())
    }
    fn notify_pointer_button(
        &self,
        _handle: ObjectPath<'_>,
        _options: Options,
        code: i32,
        state: u32,
    ) {
        self.record(format!("button:{code}:{state}"));
    }
    fn notify_pointer_motion(&self, _handle: ObjectPath<'_>, _options: Options, x: f64, y: f64) {
        self.record(format!("move:{x}:{y}"));
    }
    fn notify_pointer_axis_discrete(
        &self,
        _handle: ObjectPath<'_>,
        _options: Options,
        axis: u32,
        steps: i32,
    ) {
        self.record(format!("scroll:{axis}:{steps}"));
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn persistent_grants_rotate_and_forget() {
    use std::os::unix::fs::PermissionsExt;
    let bus = Bus::new();
    let conn = bus.connect().await;
    screen(&conn, false).await;
    conn.request_name("org.freedesktop.portal.Desktop")
        .await
        .unwrap();
    let portal = Portal::default();
    conn.object_server()
        .at("/org/freedesktop/portal/desktop", portal.clone())
        .await
        .unwrap();
    let dir = tempfile::Builder::new()
        .permissions(std::fs::Permissions::from_mode(0o700))
        .tempdir()
        .unwrap();
    let tool = dir.path().join("secret-tool");
    let run = |args: &[&str]| {
        let output = super::binary()
            .env("DBUS_SESSION_BUS_ADDRESS", &bus.address)
            .env("XDG_RUNTIME_DIR", dir.path())
            .env("PATH", dir.path())
            .args(args)
            .output()
            .unwrap();
        let text = String::from_utf8(output.stdout).unwrap();
        assert!(!text.contains("fixture-"));
        serde_json::from_str::<serde_json::Value>(&text).unwrap()
    };
    assert_eq!(
        run(&["permissions", "grant"])["error"],
        "secret_service_unavailable"
    );
    assert!(
        std::process::Command::new("rustc")
            .args(["--edition=2024", "tests/fixtures/secret_tool.rs", "-o"])
            .arg(&tool)
            .status()
            .unwrap()
            .success()
    );
    let status = &["permissions", "status"];
    assert_eq!(run(status)["saved"], false);
    let grant = run(&["permissions", "grant"]);
    assert_eq!(grant["saved"], true, "{grant}");
    assert_eq!(run(status)["saved"], true);
    assert_eq!(
        run(&["permissions", "status", "--devices", "pointer"])["saved"],
        false
    );
    for token in ["fixture-first", "fixture-next"] {
        let opened = run(&["input-session", "both"]);
        assert_eq!(opened["restore_requested"], true, "{opened}");
        assert!(portal.log.lock().unwrap().iter().any(|s| s == token));
    }
    assert_eq!(run(&["permissions", "revoke"])["saved"], false);
    assert_eq!(run(status)["saved"], false);
    assert_eq!(
        run(&["input-session", "both"])["restore_requested"],
        serde_json::Value::Null
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn portal_grants_and_order() {
    let bus = Bus::new();
    let conn = bus.connect().await;
    screen(&conn, false).await;
    conn.request_name("org.freedesktop.portal.Desktop")
        .await
        .unwrap();
    let portal = Portal::default();
    let path = "/org/freedesktop/portal/desktop";
    conn.object_server().at(path, portal.clone()).await.unwrap();
    let responses = bus.pipe(
        &["batch", "--control", "--interactive"],
        r#"{"cmd":"input-session","devices":"both"}
{"cmd":"key"}
{"cmd":"mouse","kind":"arc","segments":80,"center":"0,0","radius":"1"}
{"cmd":"key","chord":"a"}
{"cmd":"input-session","devices":"close"}"#,
    );
    assert_eq!(responses[1]["missing_field"], "chord");
    assert_eq!(responses[2]["error"], "invalid_segments");
    assert_eq!(responses[2]["continuing"], true);
    assert_eq!(responses[3]["sent"], true);
    assert_eq!(responses[4]["open"], false);
    assert_eq!(
        portal
            .log
            .lock()
            .unwrap()
            .iter()
            .filter(|v| v.starts_with("select:"))
            .count(),
        1
    );
    portal.log.lock().unwrap().clear();
    assert_eq!(bus.run(&["status"])["portal_device_mask"], 3);
    assert_eq!(bus.run(&["status"])["portal_versions"]["remote_desktop"], 2);
    assert!(portal.log.lock().unwrap().is_empty());
    let rows = bus.pipe(
        &["batch", "--control"],
        r#"{"cmd":"key","chord":"Ctrl+S"}
{"cmd":"move","dx":-1,"dy":2}
{"cmd":"scroll","steps":-3}
{"cmd":"click","button":"right"}
{"cmd":"click","button":"middle"}"#,
    );
    assert_eq!(rows.len(), 5, "{rows:?}");
    assert!(rows.iter().all(|v| v["sent"] == true));
    assert_eq!(
        *portal.log.lock().unwrap(),
        [
            "select:1",
            "key:65507:1",
            "key:115:1",
            "key:115:0",
            "key:65507:0",
            "select:2",
            "move:-1:2",
            "scroll:0:-3",
            "button:273:1",
            "button:273:0",
            "button:274:1",
            "button:274:0"
        ]
    );
    for key in ["a+b+c+d+e+f", "F36", "ctrl+unknown"] {
        assert_eq!(bus.run(&["key", key])["error"], "invalid_key");
    }
    assert_eq!(bus.run(&["click", "bad"])["error"], "invalid_button");
    portal.log.lock().unwrap().clear();
    for (args, error) in [
        (vec!["click", "left", "--count", "0"], "invalid_count"),
        (
            vec!["move", "1", "2", "--duration-ms", "5001"],
            "invalid_duration",
        ),
        (vec!["type", ""], "invalid_text"),
        (vec!["type", "\x01"], "invalid_text"),
        (vec!["gesture", r#"[{"down":"shift"}]"#], "unbalanced_input"),
        (
            vec!["gesture", r#"[{"button-up":"left"}]"#],
            "unbalanced_input",
        ),
        (
            vec!["gesture", r#"[{"key":"a"},{"wait":5001}]"#],
            "invalid_sequence",
        ),
        (vec!["gesture", "[]"], "invalid_sequence"),
    ] {
        assert_eq!(bus.run(&args)["error"], error);
    }
    assert!(portal.log.lock().unwrap().is_empty());
    let rows=bus.pipe(&["batch","--control"],r#"{"cmd":"gesture","sequence":[{"down":"ctrl"},{"key":"c"},{"up":"ctrl"},{"button-down":"left"},{"wait":1},{"move":[2,4]},{"button-up":"left"}]}
{"cmd":"drag","dx":-8,"dy":2,"duration_ms":32,"button":"middle"}
{"cmd":"click","button":"left","count":2}
{"cmd":"scroll","steps":1,"horizontal":true}"#);
    assert_eq!(rows.len(), 4, "{rows:?}");
    assert!(rows.iter().all(|v| v["sent"] == true), "{rows:?}");
    assert_eq!(
        *portal.log.lock().unwrap(),
        [
            "select:3",
            "key:65507:1",
            "key:99:1",
            "key:99:0",
            "key:65507:0",
            "button:272:1",
            "move:2:4",
            "button:272:0",
            "button:274:1",
            "move:-4:1",
            "move:-4:1",
            "button:274:0",
            "button:272:1",
            "button:272:0",
            "button:272:1",
            "button:272:0",
            "scroll:1:1"
        ]
    );
    portal.log.lock().unwrap().clear();
    let rows = bus.pipe(
        &["batch", "--control"],
        r#"{"cmd":"input-session","devices":"both"}
{"cmd":"input-session","devices":"both"}
{"cmd":"key","chord":"a"}
{"cmd":"move","dx":3,"dy":4}
{"cmd":"input-session","devices":"close"}
{"cmd":"input-session","devices":"keyboard"}
{"cmd":"input-session","devices":"pointer"}"#,
    );
    assert_eq!(rows.len(), 7, "{rows:?}");
    assert_eq!(
        rows[0],
        serde_json::json!({"open":true,"requested":3,"granted":3})
    );
    assert_eq!(rows[4]["open"], false);
    assert_eq!(rows[5]["requested"], 1);
    assert_eq!(rows[6]["requested"], 2);
    assert_eq!(
        *portal.log.lock().unwrap(),
        [
            "select:3", "key:97:1", "key:97:0", "move:3:4", "select:1", "select:2"
        ]
    );
    portal.log.lock().unwrap().clear();
    assert_eq!(bus.run(&["type", "Яa\n\t"])["sent"], true);
    assert_eq!(
        *portal.log.lock().unwrap(),
        [
            "select:1",
            "key:16778287:1",
            "key:16778287:0",
            "key:97:1",
            "key:97:0",
            "key:65293:1",
            "key:65293:0",
            "key:65289:1",
            "key:65289:0"
        ]
    );
    assert_eq!(
        bus.run(&["move", "20", "2", "--absolute"])["error"],
        "pointer_unavailable"
    );
    conn.request_name("org.gnome.Shell").await.unwrap();
    conn.object_server()
        .at("/org/ydodesk/Windows", Cursor)
        .await
        .unwrap();
    assert_eq!(
        bus.run(&["move", "20", "2", "--absolute"])["verified"],
        true
    );
    assert_eq!(
        bus.run(&["drag", "30", "2", "--absolute"])["error"],
        "outcome_unknown"
    );
    assert_eq!(
        bus.run(&[
            "mouse",
            "path",
            "--points",
            "[[20,2],[22,3],[20,2]]",
            "--duration-ms",
            "10"
        ])["verified"],
        true
    );
    portal.log.lock().unwrap().clear();
    assert_eq!(
        bus.run(&["click", "left", "--x", "20"])["error"],
        "invalid_coordinate"
    );
    assert_eq!(
        bus.run(&["click", "bad", "--x", "20", "--y", "2"])["error"],
        "invalid_button"
    );
    let invalid = r#"[{"kind":"path","points":[[20,2],[20,3]]},{"kind":"arc"}]"#;
    assert_eq!(bus.run(&["strokes", invalid])["error"], "invalid_path");
    assert!(portal.log.lock().unwrap().is_empty());
    let window = bus.run(&["toplevels"])["items"][0]["id"].clone();
    let uncertain=bus.pipe(&["batch","--control","--interactive"], &format!(r#"{{"cmd":"script","steps":[{{"cmd":"status"}},{{"cmd":"strokes","duration_ms":0,"paths":[{{"kind":"path","points":[[20,2],[20,3],[20,2]]}},{{"kind":"path","points":[[20,2],[30,2]]}}]}}]}}
{{"cmd":"key","chord":"b"}}
{{"cmd":"status"}}
{{"cmd":"recover","window":{window},"pid":78,"reviewed":true}}
{{"cmd":"target","pid":77}}
{{"cmd":"recover","window":{window},"pid":77,"reviewed":true}}
{{"cmd":"key","chord":"a"}}"#));
    assert_eq!(
        uncertain[0],
        serde_json::json!({"line":1,"step":2,"executed":1,"error":"outcome_unknown","retry_safe":false,"recovery_required":true,"completed":1,"interrupted":2,"last_verified":[20,2],"continuing":true})
    );
    assert_eq!(uncertain[1]["error"], "recovery_required");
    assert_eq!(uncertain[2]["session_bus"], true);
    assert_eq!(uncertain[3]["error"], "recovery_mismatch");
    assert_eq!(uncertain[4]["error"], "recovery_required");
    assert_eq!(uncertain[5]["bound"], true);
    assert_eq!(uncertain[6]["sent"], true);
    assert!(!portal.log.lock().unwrap().iter().any(|e| e == "key:98:1"));
    portal.log.lock().unwrap().clear();
    assert_eq!(
        bus.run(&[
            "click", "left", "--x", "20", "--y", "2", "--space", "desktop"
        ])["verified"],
        true
    );
    let paths = r#"[{"kind":"path","points":[[20,2],[21,2],[20,2]]},{"kind":"path","points":[[20,2],[19,3],[20,2]]}]"#;
    assert_eq!(
        bus.run(&["strokes", paths, "--duration-ms", "0"])["executed"],
        2
    );
    let commands = format!(
        r#"{{"cmd":"click","button":"left","x":20,"y":2}}
{{"cmd":"strokes","duration_ms":0,"paths":{paths}}}"#
    );
    let results = bus.pipe(&["batch", "--control"], &commands);
    assert_eq!(
        results[1],
        serde_json::json!({"executed":2,"verified":true,"end":[20,2]})
    );
    conn.object_server()
        .remove::<Cursor, _>("/org/ydodesk/Windows")
        .await
        .unwrap();
    conn.object_server()
        .at("/org/ydodesk/Windows", ChangingFocus(portal.clone()))
        .await
        .unwrap();
    portal.log.lock().unwrap().clear();
    let rows=bus.pipe(&["batch","--control"],r#"{"cmd":"target","pid":77}
{"cmd":"gesture","sequence":[{"button-down":"left"},{"wait":10},{"move":[15,30]},{"button-up":"left"}]}"#);
    assert_eq!(rows.last().unwrap()["error"], "target_lost", "{rows:?}");
    assert_eq!(
        *portal.log.lock().unwrap(),
        ["select:2", "button:272:1", "button:272:0"]
    );
    portal.log.lock().unwrap().clear();
    let rows = bus.pipe(
        &["batch", "--interactive", "--control"],
        r#"{"cmd":"input-session","devices":"both"}
{"cmd":"target","pid":77}
{"cmd":"gesture","sequence":[{"button-down":"left"},{"wait":10},{"move":[15,30]},{"button-up":"left"}]}
{"cmd":"key","chord":"b"}
{"cmd":"target","clear":true}
{"cmd":"target","pid":77}
{"cmd":"key","chord":"a"}
{"cmd":"input-session","devices":"close"}"#,
    );
    assert_eq!(rows[2]["error"], "target_lost", "{rows:?}");
    assert_eq!(rows[2]["continuing"], true);
    assert_eq!(rows[3]["error"], "rebind_required");
    assert_eq!(rows[4]["error"], "rebind_required");
    assert_eq!(rows[5]["bound"], true);
    assert_eq!(rows[6]["sent"], true);
    assert_eq!(
        *portal.log.lock().unwrap(),
        [
            "select:3",
            "button:272:1",
            "button:272:0",
            "key:97:1",
            "key:97:0"
        ]
    );
    // A malformed read must not discard the grant. A different window with
    // the same PID cannot unpause a target, even on an explicit wait.
    let dialog = bus.run(&["toplevels"])["items"][0]["id"].clone();
    conn.object_server()
        .remove::<ChangingFocus, _>("/org/ydodesk/Windows")
        .await
        .unwrap();
    conn.object_server()
        .at("/org/ydodesk/Windows", RecoveringFocus(0))
        .await
        .unwrap();
    portal.log.lock().unwrap().clear();
    let rows = bus.pipe(
        &["batch", "--interactive", "--control"],
        r#"{"cmd":"input-session","devices":"both"}
{"cmd":"toplevels"}
{"cmd":"target","pid":77}
{"cmd":"key","chord":"b"}
{"cmd":"wait-target","timeout_ms":20}
{"cmd":"key","chord":"c"}
{"cmd":"wait-target","timeout_ms":1200}
{"cmd":"key","chord":"a"}
{"cmd":"input-session","devices":"close"}"#,
    );
    assert_eq!(rows[1]["error"], "invalid_reply", "{rows:?}");
    assert_eq!(rows[1]["continuing"], true);
    assert_eq!(rows[3]["error"], "target_lost");
    assert_eq!(rows[4]["error"], "focus_timeout");
    assert_eq!(rows[5]["error"], "rebind_required");
    assert_eq!(rows[6]["bound"], true);
    assert_eq!(rows[7]["sent"], true);
    assert_eq!(
        *portal.log.lock().unwrap(),
        ["select:3", "key:97:1", "key:97:0"]
    );
    conn.object_server()
        .remove::<RecoveringFocus, _>("/org/ydodesk/Windows")
        .await
        .unwrap();
    conn.object_server()
        .at("/org/ydodesk/Windows", ModalFocus(0))
        .await
        .unwrap();
    portal.log.lock().unwrap().clear();
    let rows = bus.pipe(
        &["batch", "--interactive", "--control"],
        &r#"{"cmd":"input-session","devices":"keyboard"}
{"cmd":"target","pid":77,"recover":true}
{"cmd":"target","transition":"dialog","window":"43"}
{"cmd":"target","transition":"dialog","window":"43"}
{"cmd":"target","transition":"dialog","window":"43"}
{"cmd":"target","transition":"parent"}
{"cmd":"target","transition":"parent"}
{"cmd":"key","chord":"b"}
{"cmd":"key","chord":"a"}
{"cmd":"input-session","devices":"close"}"#
            .replace("\"43\"", &dialog.to_string()),
    );
    assert_eq!(rows[1]["bound"], true, "{rows:?}");
    assert_eq!(rows[2]["error"], "target_lost");
    assert_eq!(rows[3]["id"], dialog, "{rows:?}");
    assert_eq!(rows[4]["error"], "invalid_target");
    assert_eq!(rows[5]["error"], "target_lost");
    assert_eq!(rows[6]["id"], rows[1]["id"]);
    assert_eq!(rows[7]["error"], "target_lost");
    assert_eq!(rows[8]["sent"], true, "{rows:?}");
    assert_eq!(
        *portal.log.lock().unwrap(),
        ["select:1", "key:97:1", "key:97:0"]
    );
    for key in [
        "control_r+shift_r+alt_r+super_r+f20",
        "ctrl_l+shift_l+alt_l+super_l+f35",
        "caps_lock",
        "F13",
        "winleft+left_arrow",
        "home",
        "end",
        "pageup",
        "pagedown",
        "insert",
        "plus",
        "enter",
        "tab",
        "esc",
        "space",
        "backspace",
        "delete",
        "left",
        "right",
        "up",
        "down",
    ] {
        assert_eq!(bus.run(&["key", key])["sent"], true);
    }
    portal.log.lock().unwrap().clear();
    assert_eq!(bus.run(&["key", "ctrl+x"])["error"], "outcome_unknown");
    assert_eq!(
        *portal.log.lock().unwrap(),
        [
            "select:1",
            "key:65507:1",
            "key:120:1",
            "key:120:0",
            "key:65507:0"
        ]
    );
    conn.object_server()
        .remove::<Portal, _>(path)
        .await
        .unwrap();
    conn.object_server()
        .at(
            path,
            Portal {
                response_code: 1,
                ..Portal::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(
        bus.run(&["key", "shift+alt+super+F12"])["error"],
        "permission_denied"
    );
    conn.object_server()
        .remove::<Portal, _>(path)
        .await
        .unwrap();
    conn.object_server()
        .at(
            path,
            Portal {
                response_code: 2,
                ..Portal::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(bus.run(&["key", "a"])["error"], "portal_failed");
}

pub(super) struct Cursor;

struct ChangingFocus(Portal);
#[zbus::interface(name = "org.ydodesk.Windows")]
impl ChangingFocus {
    fn request(&self, _data: &str) -> String {
        let changed = self
            .0
            .log
            .lock()
            .unwrap()
            .iter()
            .any(|e| e == "button:272:1");
        serde_json::json!({"items":[{"id":if changed{"43"}else{"42"},"pid":77,"active":true}]})
            .to_string()
    }
}

struct ModalFocus(u32);
#[zbus::interface(name = "org.ydodesk.Windows")]
impl ModalFocus {
    fn request(&mut self, _data: &str) -> String {
        self.0 += 1;
        // A foreign dialog, the intended dialog, then a reused parent ID.
        let id = if (2..=5).contains(&self.0) {
            "43"
        } else {
            "42"
        };
        let pid = if matches!(self.0, 2 | 7) { 78 } else { 77 };
        serde_json::json!({"items":[{"id":id,"pid":pid,"active":true}]}).to_string()
    }
}

struct RecoveringFocus(u32);
#[zbus::interface(name = "org.ydodesk.Windows")]
impl RecoveringFocus {
    fn request(&mut self, _data: &str) -> String {
        self.0 += 1;
        if self.0 == 1 {
            return "invalid".into();
        }
        let id = if (3..=5).contains(&self.0) {
            "43"
        } else {
            "42"
        };
        serde_json::json!({"items":[{"id":id,"pid":77,"active":true}]}).to_string()
    }
}

#[zbus::interface(name = "org.ydodesk.Windows")]
impl Cursor {
    fn request(&self, data: &str) -> String {
        if !data.contains("pointer") {
            return r#"{"items":[{"id":"42","pid":77,"active":true}]}"#.into();
        }
        r#"{"x":20,"y":2}"#.into()
    }
}
