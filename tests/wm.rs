mod common;
#[path = "wm/wayland.rs"]
mod wayland;
use common::{Bus, binary, screen};
use serde_json::{Value, json};
use std::io::{Read, Write};
use std::os::unix::net::UnixListener;
use std::sync::{Arc, Mutex};
use std::time::Duration;

struct Shell {
    current: u32,
    row: Value,
}

#[zbus::interface(name = "org.ydodesk.Windows")]
impl Shell {
    fn request(&mut self, data: &str) -> String {
        let r: Value = serde_json::from_str(data).unwrap();
        let n = r["number"].as_u64().unwrap() as u32;
        match r["op"].as_str().unwrap() {
            "lock" => return self.row.to_string(),
            "list" => {
                if self.current == 99 {
                    self.current = 1;
                    return json!({"items":[]}).to_string();
                }
                return json!({"items":if self.row.is_null(){vec![]} else {vec![self.row.clone()]}})
                    .to_string();
            }
            "spaces" => return json!({"count":3,"current":self.current}).to_string(),
            "switch" if n > 3 => return json!({"error":"invalid_workspace"}).to_string(),
            "switch" if n == 3 => {}
            "switch" => self.current = n,
            "move" => self.row["workspace"] = json!(n),
            "raise" => self.row["topmost"] = json!(true),
            "pointer" => return json!({"x":12,"y":14,"screen":0,"id":"42"}).to_string(),
            "geometry" | "properties" => {
                let key = r["op"].as_str().unwrap();
                for (field, val) in r["patch"].as_object().unwrap() {
                    self.row[key][field] = val.clone();
                    if field == "height" && val == 1120 {
                        self.row[key][field] = json!(1121);
                    }
                }
            }
            "minimize" => self.row["minimized"] = json!(true),
            "restore" => self.row["minimized"] = json!(false),
            "maximize" => self.row["maximized"] = json!(true),
            "unmaximize" => self.row["maximized"] = json!(false),
            "focus" => self.row["active"] = json!(true),
            "close" => self.row = Value::Null,
            _ => panic!(),
        }
        "{}".into()
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn shell_mode_is_used_only_without_an_active_saver() {
    let bus = Bus::new();
    let conn = bus.connect().await;
    conn.request_name("org.gnome.Shell").await.unwrap();
    assert!(bus.run(&["status"])["locked"].is_null());
    let server = conn.object_server();
    let path = "/org/ydodesk/Windows";
    for (row, expected) in [
        (json!({"error":"locked"}), json!(true)),
        (json!({"error":"failed"}), Value::Null),
        (json!({"locked":null}), Value::Null),
        (json!({"locked":false}), json!(false)),
    ] {
        server.at(path, Shell { current: 1, row }).await.unwrap();
        assert_eq!(bus.run(&["status"])["locked"], expected);
        server.remove::<Shell, _>(path).await.unwrap();
    }
    server
        .at(
            path,
            Shell {
                current: 1,
                row: json!({"locked":false}),
            },
        )
        .await
        .unwrap();
    screen(&conn, true).await;
    assert_eq!(bus.run(&["status"])["locked"], true);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn launch_then_bind_only_a_unique_new_active_window() {
    let bus = Bus::new();
    let conn = bus.connect().await;
    screen(&conn, false).await;
    conn.request_name("org.gnome.Shell").await.unwrap();
    let row = json!({"id":"42","pid":77,"app_id":"sample","active":true});
    conn.object_server()
        .at("/org/ydodesk/Windows", Shell { current: 99, row })
        .await
        .unwrap();
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("applications");
    std::fs::create_dir(&root).unwrap();
    std::fs::write(
        root.join("sample.desktop"),
        "[Desktop Entry]\nType=Application\nName=Sample\nExec=/bin/true\n",
    )
    .unwrap();
    let run = |app: &str, ms: &str| {
        let out = binary()
            .env("DBUS_SESSION_BUS_ADDRESS", &bus.address)
            .env("XDG_DATA_HOME", dir.path())
            .env("XDG_DATA_DIRS", dir.path())
            .args(["app", "launch", "sample", "--bind", app, "--timeout-ms", ms])
            .output()
            .unwrap();
        serde_json::from_slice::<Value>(&out.stdout).unwrap()
    };
    assert_eq!(run("", "500")["error"], "invalid_target");
    assert_eq!(run("sample", "0")["error"], "invalid_timeout");
    let reply = run("sample", "1000");
    assert_eq!(reply["bound"], true, "{reply}");
    assert_eq!(run("sample", "1000")["error"], "ambiguous_window");
    assert_eq!(run("other", "150")["error"], "launch_unverified");
}

struct FocusFixture {
    active: bool,
    pid: u32,
    replace_on: &'static str,
    requests: Arc<Mutex<Vec<String>>>,
}

#[zbus::interface(name = "org.ydodesk.Windows")]
impl FocusFixture {
    fn request(&mut self, data: &str) -> String {
        let request: Value = serde_json::from_str(data).unwrap();
        let op = request["op"].as_str().unwrap();
        if op == "list" {
            return json!({"items":[
                {"id":"42","pid":self.pid,"active":self.active,"minimized":!self.active,
                    "actions":["focus","minimize"]},
                {"id":"43","pid":78,"active":!self.active,"actions":[]}
            ]})
            .to_string();
        }
        self.requests.lock().unwrap().push(op.into());
        self.active = op == "focus";
        if op == self.replace_on {
            self.pid = 79;
        }
        "{}".into()
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn switch_checks_identity_and_commits_only_verified_focus() {
    for (replace_on, pid, expected) in [
        ("never", 77, None),
        ("never", 0, Some("invalid_target")),
        ("never", 99, Some("target_lost")),
        ("focus", 77, Some("outcome_unknown")),
    ] {
        let bus = Bus::new();
        let conn = bus.connect().await;
        screen(&conn, false).await;
        conn.request_name("org.gnome.Shell").await.unwrap();
        let requests = Arc::new(Mutex::new(Vec::new()));
        let fixture = FocusFixture {
            active: false,
            pid: 77,
            replace_on,
            requests: requests.clone(),
        };
        conn.object_server()
            .at("/org/ydodesk/Windows", fixture)
            .await
            .unwrap();
        let switch = json!({"cmd":"switch","window":"@w1","pid":pid});
        assert_eq!(
            bus.run(&["switch", "@w1", "77"])["error"],
            "batch_or_mcp_required"
        );
        assert_eq!(
            bus.pipe(&["batch"], &switch.to_string())[0]["error"],
            "read_only"
        );
        let rows = bus.pipe(
            &["batch", "--interactive", "--control"],
            &format!(
                r#"{{"cmd":"window-search","fields":["ref"]}}
{{"cmd":"target","pid":78}}
{switch}
{{"cmd":"binding"}}"#
            ),
        );
        assert_eq!(rows[2]["error"].as_str(), expected, "{rows:?}");
        assert_eq!(requests.lock().unwrap().len(), usize::from(pid == 77));
        if expected.is_none() {
            assert_eq!(rows[2]["bound"], true);
            assert_eq!(rows[3]["pid"], 77);
        } else if let Some(binding) = rows.get(3) {
            assert_eq!(binding["pid"], 78);
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn refocus_requires_the_original_binding_before_and_after_activation() {
    for replace_on in ["never", "minimize", "focus"] {
        let bus = Bus::new();
        let conn = bus.connect().await;
        screen(&conn, false).await;
        conn.request_name("org.gnome.Shell").await.unwrap();
        let requests = Arc::new(Mutex::new(Vec::new()));
        let fixture = FocusFixture {
            active: true,
            pid: 77,
            replace_on,
            requests: requests.clone(),
        };
        conn.object_server()
            .at("/org/ydodesk/Windows", fixture)
            .await
            .unwrap();
        let rows = bus.pipe(
            &["batch", "--interactive", "--control"],
            r#"{"cmd":"window-search","fields":["ref"]}
{"cmd":"target","pid":77}
{"cmd":"refocus"}
{"cmd":"window","id":"@w1","action":"minimize"}
{"cmd":"target","pid":77}
{"cmd":"target","clear":true}
{"cmd":"refocus"}
{"cmd":"refocus"}
{"cmd":"binding"}"#,
        );
        assert_eq!(rows[2]["bound"], true, "{rows:?}");
        assert_eq!(rows[4]["error"], "target_lost", "{rows:?}");
        assert_eq!(rows[5]["error"], "rebind_required", "{rows:?}");
        for row in &rows[4..6] {
            assert_eq!(row["hint"], "check_binding_then_refocus_or_rebind");
            assert_eq!(row["retry_safe"], false);
        }
        let requests = requests.lock().unwrap();
        if replace_on == "minimize" {
            assert_eq!(rows[6]["error"], "target_lost", "{rows:?}");
            assert_eq!(*requests, ["minimize"]);
        } else {
            assert_eq!(*requests, ["minimize", "focus"]);
            if replace_on == "focus" {
                assert_eq!(rows[6]["error"], "outcome_unknown", "{rows:?}");
                assert_eq!(rows[7]["error"], "recovery_required", "{rows:?}");
            } else {
                assert_eq!(rows[6], rows[1]);
                assert_eq!(rows[8]["active"], true);
            }
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn desktop_regression_window_and_script_scope() {
    let bus = Bus::new();
    let conn = bus.connect().await;
    screen(&conn, false).await;
    conn.request_name("org.gnome.Shell").await.unwrap();
    let requests = Arc::new(Mutex::new(Vec::new()));
    let fixture = FocusFixture {
        active: true,
        pid: 77,
        replace_on: "never",
        requests: requests.clone(),
    };
    conn.object_server()
        .at("/org/ydodesk/Windows", fixture)
        .await
        .unwrap();
    let rows = bus.pipe(
        &["batch", "--interactive", "--control"],
        r#"{"cmd":"window-search","fields":["ref"]}
{"cmd":"window","id":"@w1","action":"activate"}
{"cmd":"js","pid":78,"source":"desktop.window()"}
{"cmd":"js","pid":78,"write":true,"source":"desktop.window()"}
{"cmd":"target","window":"@w1"}
{"cmd":"binding"}"#,
    );
    assert_eq!(rows.len(), 6, "{rows:?}");
    assert_eq!(rows[2]["error"], "wrong_app");
    assert_eq!(rows[2]["hint"], "check_active_window_and_pid");
    assert_eq!(rows[3]["error"], "wrong_app");
    assert_eq!(rows[3]["retry_safe"], false);
    assert_eq!(rows[5]["active"], true);
    assert_eq!(*requests.lock().unwrap(), ["focus"]);
    let delta = bus.pipe(
        &["batch", "--control"],
        r#"{"cmd":"window-search","diff":true,"active":true}
{"cmd":"window-search","diff":true,"active":true}
{"cmd":"window","id":"@w1","action":"minimize"}
{"cmd":"window-search","diff":true,"active":true}
{"cmd":"window-search","diff":true,"limit":1}
{"cmd":"window-search","diff":true,"active":true}"#,
    );
    assert_eq!(delta[0]["delta"]["reset"], true, "{delta:?}");
    assert_eq!(delta[1]["items"], json!([]));
    assert_eq!(delta[3]["delta"]["removed"], json!(["@w1"]));
    assert_eq!(delta[3]["items"][0]["pid"], 78);
    assert_eq!(delta[4]["truncated"], true);
    assert!(delta[4].get("delta").is_none());
    assert_eq!(delta[5]["delta"]["reset"], false);
    let wide = json!({"cmd":"window-search","titles":true,"diff":true,
        "fields":["id","pid","active","geometry","client_geometry","app_id","title","class","workspace","actions"]});
    let rows = bus.pipe(&["batch"], &format!("{wide}\n{wide}"));
    assert_eq!(rows[0]["items"].as_array().unwrap().len(), 2);
    assert_eq!(rows[1]["items"], json!([]));
    assert_eq!(
        bus.run(&["window-search", "--diff", "--fields", "active"])["error"],
        "missing_identity"
    );
    assert_eq!(*requests.lock().unwrap(), ["focus", "minimize"]);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn shell_extension_is_optional_and_validates_replies() {
    let bus = Bus::new();
    let conn = bus.connect().await;
    screen(&conn, false).await;
    conn.request_name("org.gnome.Shell").await.unwrap();
    assert_eq!(bus.run(&["toplevels"])["error"], "gnome_extension_required");
    assert_eq!(bus.run(&["refocus"])["error"], "batch_or_mcp_required");
    assert_eq!(
        bus.pipe(&["batch", "--control"], r#"{"cmd":"refocus"}"#)[0]["error"],
        "invalid_target"
    );
    let row = json!({"id":"42","pid":77,"class":"Sample","active":true,"workspace":1,"title":"private",
        "screen":{"x":100,"y":0,"width":200,"height":120},
        "geometry":{"x":10,"y":20,"width":100,"height":100},"properties":{"above":false,"below":false},
        "actions":["focus","raise","minimize","restore","maximize","unmaximize","move","close"]});
    conn.object_server()
        .at("/org/ydodesk/Windows", Shell { current: 1, row })
        .await
        .unwrap();
    let list = bus.run(&["toplevels"]);
    let id = list["items"][0]["id"].as_str().unwrap();
    assert!(id.starts_with("gnome:"));
    let rows = bus.pipe(
        &["batch", "--control"],
        r#"{"cmd":"binding"}
{"cmd":"window-search","fields":["ref","pid","active"]}
{"cmd":"target","window":"@w1"}
{"cmd":"binding"}
{"cmd":"diagnose","pid":77}"#,
    );
    assert_eq!(rows[0]["bound"], false);
    assert_eq!(
        rows[1]["items"],
        json!([{"ref":"@w1","pid":77,"active":true}])
    );
    assert_eq!(rows[3]["active"], true);
    assert_eq!(rows[4]["windows"], 1);
    assert!(rows[4]["atspi"].is_string());
    assert_eq!(bus.run(&["diagnose", "0"])["error"], "invalid_target");
    assert_eq!(
        bus.run(&["window-search", "--fields", "title"])["error"],
        "title_requires_titles"
    );
    let rows = bus.pipe(
        &["batch", "--interactive"],
        r#"{"cmd":"window-search","fields":["ref"]}
{"cmd":"window-search","fields":["title"]}
{"cmd":"window-search","fields":["id","id"]}
{"cmd":"window-search","id":"@w1","fields":["title"],"titles":true}"#,
    );
    assert_eq!(rows[1]["continuing"], true);
    assert_eq!(rows[2]["continuing"], true);
    assert_eq!(rows[3]["items"][0], json!({"title":"private"}));
    assert_eq!(
        bus.run(&["window-search", "--fields", "id,id"])["error"],
        "invalid_field"
    );
    let projection = bus.run(&[
        "window-search",
        "--fields",
        "id,geometry,client_geometry,app_id,title,class,workspace,actions",
        "--titles",
    ]);
    assert_eq!(projection["items"][0]["title"], "private");
    assert_eq!(projection["items"][0]["id"], id);
    let actions = bus.pipe(
        &["batch", "--control"],
        &format!(
            r#"{{"cmd":"target","pid":77}}
{{"cmd":"wait","window_active":"{id}"}}
{{"cmd":"wait","closed":"{id}missing"}}
{{"cmd":"app","operation":"wait","pid":77}}
{{"cmd":"app","operation":"focus","query":"{id}"}}
{{"cmd":"target","clear":true}}"#
        ),
    );
    assert_eq!(actions[0]["bound"], true, "{actions:?}");
    assert_eq!(
        bus.run(&["wait", "--closed", "gnome:missing"])["error"],
        "stale_id"
    );
    assert_eq!(actions.last().unwrap()["bound"], false, "{actions:?}");
    assert_eq!(bus.run(&["target", "--pid", "88"])["error"], "target_lost");
    assert_eq!(bus.run(&["app", "wait", "--pid", "77"])["id"], id);
    for (ms, expected) in [("30000", "id"), ("60001", "error")] {
        let r = bus.run(&["app", "wait", "--pid", "77", "--timeout-ms", ms]);
        assert_eq!(
            r[expected],
            if ms == "30000" { id } else { "invalid_timeout" }
        );
    }
    assert_eq!(
        bus.run(&["move", "101", "0", "--space", &format!("window:{id}")])["error"],
        "outside_target"
    );
    assert_eq!(
        bus.run(&["app", "wait", "--pid", "88", "--timeout-ms", "50"])["error"],
        "condition_timeout"
    );
    assert_eq!(bus.run(&["pointer"])["id"], id);
    assert_eq!(bus.run(&["window", id, "raise"])["verified"], true);
    let filtered = bus.run(&[
        "window-search",
        "^sam",
        "--field",
        "class",
        "--all",
        "--pid",
        "77",
        "--workspace",
        "1",
        "--active",
        "--id",
        id,
    ]);
    assert_eq!(filtered["items"][0]["id"], id, "{filtered}");
    assert!(!filtered.to_string().contains("private"));
    assert_eq!(
        bus.run(&["window-search", "priv", "--titles"])["items"][0]["title"],
        "private"
    );
    for (flag, value, err) in [
        ("--limit", "0", "invalid_limit"),
        ("--field", "bad", "invalid_field"),
    ] {
        assert_eq!(bus.run(&["window-search", flag, value])["error"], err);
    }
    assert_eq!(bus.run(&["window-search", "["])["error"], "invalid_pattern");
    let place = bus.run(&[
        "window-geometry",
        id,
        "--x",
        "50%",
        "--width",
        "90%",
        "--height",
        "80",
    ]);
    assert_eq!(place["applied"], json!({"x":200,"width":180,"height":80}));
    assert_eq!(
        bus.run(&["window-geometry", id, "--relative", "--x", "-5"])["applied"]["x"],
        195
    );
    for n in ["0", "-1", "bad", "10001%"] {
        assert_eq!(
            bus.run(&["window-geometry", id, &format!("--width={n}")])["error"],
            "invalid_geometry"
        );
    }
    assert_eq!(bus.run(&["window-geometry", id])["error"], "empty_change");
    let adjust = json!({"cmd":"window-geometry","id":id,"x":-4,"y":"25%","height":1120});
    let result = bus.pipe(
        &["batch", "--interactive", "--control"],
        &format!("{adjust}\n{{\"cmd\":\"window-search\"}}"),
    );
    assert_eq!(result[0]["error"], "geometry_mismatch");
    assert_eq!(result[0]["verified"], false);
    assert_eq!(result[0]["requested"]["x"], -4);
    assert_eq!(result[0]["requested"]["height"], 1120);
    assert_eq!(result[0]["actual"]["height"], 1121);
    assert_eq!(result[1]["items"][0]["geometry"]["height"], 1121);
    assert_eq!(
        bus.run(&["window-state", id, "--add", "above,below"])["error"],
        "conflicting_state"
    );
    assert_eq!(
        bus.run(&["window-state", id, "--add", "above", "--toggle", "above"])["error"],
        "conflicting_state"
    );
    assert_eq!(
        bus.run(&["window-state", id, "--toggle", "above"])["applied"]["above"],
        true
    );
    assert_eq!(
        bus.run(&["window-state", id, "--remove", "above"])["applied"]["above"],
        false
    );
    let request = json!({"cmd":"window-search","active":true});
    assert_eq!(
        bus.pipe(&["batch"], &request.to_string())[0]["items"][0]["id"],
        id
    );
    assert!(!list.to_string().contains("private"));
    assert_eq!(bus.run(&["workspace", "2"])["current"], 2);
    assert_eq!(bus.run(&["workspace", "4"])["error"], "invalid_workspace");
    assert_eq!(bus.run(&["workspace", "3"])["error"], "outcome_unknown");
    assert_eq!(bus.run(&["window", "wrong", "focus"])["error"], "stale_id");
    assert_eq!(
        bus.run(&["window", id, "move"])["error"],
        "invalid_workspace"
    );
    assert_eq!(
        bus.run(&["window", id, "fullscreen"])["error"],
        "unsupported_action"
    );
    let batch = json!({"cmd":"window","id":id,"action":"focus"}).to_string();
    assert_eq!(bus.pipe(&["batch"], &batch)[0]["error"], "read_only");
    assert_eq!(
        bus.pipe(&["batch", "--control"], &batch)[0]["verified"],
        true
    );
    for action in ["minimize", "restore", "maximize", "unmaximize", "close"] {
        assert_eq!(bus.run(&["window", id, action])["verified"], true);
    }
    assert_eq!(bus.run(&["window", id, "focus"])["error"], "stale_id");
    for (backend, reason) in [("bad", "invalid_backend"), ("sway", "backend_unavailable")] {
        let result = binary()
            .env("YDODESK_WM", backend)
            .arg("workspaces")
            .output()
            .unwrap();
        assert_eq!(
            serde_json::from_slice::<Value>(&result.stdout).unwrap()["error"],
            reason
        );
    }
}

#[derive(Clone, Default)]
struct Script(Arc<Mutex<Option<Value>>>);
#[zbus::interface(name = "org.kde.kwin.Scripting")]
impl Script {
    #[zbus(name = "loadScript")]
    fn load(&self, path: &str, plugin: &str) -> i32 {
        let data = std::fs::read_to_string(path).unwrap();
        let input = data
            .lines()
            .next()
            .unwrap()
            .strip_prefix("const input = ")
            .unwrap()
            .strip_suffix(';')
            .unwrap();
        assert!(plugin.starts_with("ydodesk_"));
        let payload: Value = serde_json::from_str(input).unwrap();
        if payload["request"]["titles"] == false {
            return -1;
        }
        *self.0.lock().unwrap() = Some(payload);
        7
    }
    #[zbus(name = "unloadScript")]
    fn unload(&self, _plugin: &str) -> bool {
        self.0.lock().unwrap().take().is_some()
    }
}
struct Handle(Script);
#[zbus::interface(name = "org.kde.kwin.Script")]
impl Handle {
    #[zbus(name = "run")]
    async fn run(&self, #[zbus(connection)] conn: &zbus::Connection) {
        let input = self.0.0.lock().unwrap().clone().unwrap();
        let reply =
            json!({"items":[{"id":"fixture","actions":[],"title":"Qt Window"}]}).to_string();
        conn.call_method(
            Some(input["bus"].as_str().unwrap()),
            input["path"].as_str().unwrap(),
            Some("org.ydodesk.Windows"),
            "Finish",
            &(reply,),
        )
        .await
        .unwrap();
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn transient_kwin_script_is_unloaded() {
    let bus = Bus::new();
    let conn = bus.connect().await;
    conn.request_name("org.kde.KWin").await.unwrap();
    screen(&conn, false).await;
    let script = Script::default();
    assert_eq!(bus.run(&["toplevels"])["error"], "script_unavailable");
    conn.object_server()
        .at("/Scripting", script.clone())
        .await
        .unwrap();
    assert_eq!(bus.run(&["toplevels"])["error"], "script_unavailable");
    assert_eq!(
        bus.run(&["toplevels", "--titles"])["error"],
        "outcome_unknown"
    );
    assert!(script.0.lock().unwrap().is_none());
    conn.object_server()
        .at("/Scripting/Script7", Handle(script.clone()))
        .await
        .unwrap();
    let reply = bus.run(&["toplevels", "--titles"]);
    assert_eq!(reply["backend"], "kwin", "{reply}");
    assert_eq!(reply["items"][0]["title"], "Qt Window");
    assert!(script.0.lock().unwrap().is_none());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn sway_tree_and_numbered_workspaces() {
    let bus = Bus::new();
    let conn = bus.connect().await;
    screen(&conn, false).await;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("sway");
    let socket = UnixListener::bind(&path).unwrap();
    let server = std::thread::spawn(move || {
        let (mut current, mut ws, mut fullscreen, mut closed) = (1, 1, 0, false);
        for stream in socket.incoming() {
            let mut s = stream.unwrap();
            let mut header = [0; 14];
            if s.read_exact(&mut header).is_err() {
                break;
            }
            assert_eq!(&header[..6], b"i3-ipc");
            let mut data = vec![0; u32::from_ne_bytes(header[6..10].try_into().unwrap()) as usize];
            s.read_exact(&mut data).unwrap();
            let body = String::from_utf8(data).unwrap();
            let reply=match u32::from_ne_bytes(header[10..].try_into().unwrap()){
                1=>json!([{"num":current,"focused":true},{"num":-1,"focused":false}]),
                4=>{
                    let nodes=if closed{vec![]}else{vec![json!({"pid":7,"id":5,"name":"Fixture","focused":true,"fullscreen_mode":fullscreen,"window_rect":{"x":2,"y":2,"width":496,"height":71},"deco_rect":{"height":25},"rect":{"width":500,"height":75,"x":1,"y":30}})]};
                    json!({"type":"root","nodes":[{"type":"output","rect":{"width":1000,"height":800,"x":0,"y":0},"nodes":[{"type":"workspace","num":ws,"floating_nodes":nodes}]}]})
                }
                0=>{
                    match body.as_str(){
                        "workspace number 2"=>current=2,
                        "[con_id=5] focus"=>{},
                        "[con_id=5] resize set 500 px 100 px, move absolute position 1 px 5 px"=>{},
                        "[con_id=5] fullscreen enable"=>fullscreen=1,
                        "[con_id=5] fullscreen disable"=>fullscreen=0,
                        "[con_id=5] move container to workspace number 2"=>ws=2,
                        "[con_id=5] kill"=>closed=true,
                        _=>panic!("unexpected IPC {body}")
                    }
                    json!([{"success":true}])
                }
                _=>panic!(),
            }.to_string();
            header[6..10].copy_from_slice(&(reply.len() as u32).to_ne_bytes());
            s.write_all(&header).unwrap();
            s.write_all(reply.as_bytes()).unwrap();
        }
    });
    let run = |args: &[&str]| {
        let reply = binary()
            .env("DBUS_SESSION_BUS_ADDRESS", &bus.address)
            .env("SWAYSOCK", &path)
            .args(args)
            .output()
            .unwrap();
        serde_json::from_slice::<Value>(&reply.stdout).unwrap()
    };
    let list = run(&["toplevels", "--titles"]);
    let id = list["items"][0]["id"].as_str().unwrap();
    assert_eq!(list["items"][0]["title"], "Fixture");
    let rows = run(&["window-search", "--active"]);
    assert_eq!(rows["items"][0]["client_geometry"]["y"], 32);
    assert_eq!(
        run(&["window-geometry", id, "--width", "50%", "--x", "1"])["verified"],
        true
    );
    assert_eq!(
        run(&["window-state", id, "--add", "fullscreen"])["verified"],
        true
    );
    assert_eq!(
        run(&["window-state", id, "--remove", "fullscreen"])["verified"],
        true
    );
    assert_eq!(run(&["workspaces"])["numbers"], json!([1, null]));
    assert_eq!(run(&["workspace", "2"])["current"], 2);
    assert_eq!(
        run(&["window", id, "move", "--workspace", "2"])["verified"],
        true
    );
    for action in ["focus", "fullscreen", "unfullscreen", "close"] {
        assert_eq!(run(&["window", id, action])["verified"], true);
    }
    drop(std::os::unix::net::UnixStream::connect(&path).unwrap());
    server.join().unwrap();
}
