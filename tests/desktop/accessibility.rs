use super::{Bus, screen};
#[path = "dialog.rs"]
mod dialog;
#[path = "recovery.rs"]
mod recovery;
use atspi::{ObjectRef, ObjectRefOwned, Role, State, StateSet};
use std::sync::{Arc, Mutex};
use zbus::{Connection, zvariant::ObjectPath};

struct Address(String);

#[zbus::interface(name = "org.a11y.Bus")]
impl Address {
    fn get_address(&self) -> String {
        self.0.clone()
    }
}

struct Status;

#[zbus::interface(name = "org.a11y.Status")]
impl Status {
    #[zbus(property)]
    fn is_enabled(&self) -> bool {
        true
    }
}

struct Widget(Role, &'static str, Vec<&'static str>);

#[zbus::interface(name = "org.a11y.atspi.Accessible")]
impl Widget {
    #[zbus(property)]
    fn description(&self) -> &str {
        assert_ne!(self.0, Role::PasswordText);
        "Save a copy"
    }
    #[zbus(property)]
    fn child_count(&self) -> i32 {
        self.2.len() as i32
    }
    #[zbus(property)]
    fn name(&self) -> &str {
        assert_ne!(self.0, Role::PasswordText);
        self.1
    }
    fn get_role(&self) -> Role {
        self.0
    }
    fn get_state(&self) -> StateSet {
        match self.0 {
            Role::Panel => StateSet::new(State::Enabled | State::Showing | State::Visible),
            Role::Entry if self.1 == "Hidden" => StateSet::new(State::Enabled | State::Editable),
            Role::Entry if matches!(self.1, "Document" | "Modified") => {
                StateSet::new(State::Enabled | State::Showing | State::Focused | State::Editable)
            }
            Role::Entry => StateSet::new(State::Enabled | State::Focused | State::Editable),
            Role::Window | Role::Dialog => StateSet::new(State::Enabled | State::Active),
            Role::Alert if self.1 == "Warning" => StateSet::new(State::Active),
            Role::Alert => StateSet::new(State::Active | State::Modal),
            Role::Label => StateSet::empty(),
            Role::Button if self.1 == "Confirm" => StateSet::new(State::Sensitive | State::Showing),
            Role::Button => StateSet::new(State::Sensitive),
            _ => StateSet::new(State::Enabled),
        }
    }
    #[zbus(property)]
    fn parent(&self, #[zbus(connection)] conn: &Connection) -> ObjectRefOwned {
        let parent = match self.1 {
            "Sibling" => "/app",
            "Orphan" => "/unknown",
            _ => "/window",
        };
        ObjectRef::new_owned(
            conn.unique_name().unwrap().to_owned().into_inner(),
            ObjectPath::try_from(parent).unwrap(),
        )
    }
    fn get_children(&self, #[zbus(connection)] conn: &Connection) -> Vec<ObjectRefOwned> {
        self.2
            .iter()
            .map(|path| {
                ObjectRef::new_owned(
                    conn.unique_name().unwrap().to_owned().into_inner(),
                    ObjectPath::try_from(*path).unwrap(),
                )
            })
            .collect()
    }
    fn get_interfaces(&self) -> Vec<&str> {
        match self.0 {
            Role::Button => vec!["org.a11y.atspi.Action"],
            Role::Window | Role::Panel => vec!["org.a11y.atspi.Component"],
            Role::Table => vec!["org.a11y.atspi.Table"],
            Role::Entry => vec![
                "org.a11y.atspi.Component",
                "org.a11y.atspi.EditableText",
                "org.a11y.atspi.Text",
            ],
            Role::Label | Role::Slider => vec!["org.a11y.atspi.Value"],
            _ => vec!["org.a11y.atspi.Accessible"],
        }
    }
}

#[derive(Clone, Default)]
struct Recorder(Arc<Mutex<Vec<String>>>);

struct Grid;

#[zbus::interface(name = "org.a11y.atspi.Table")]
impl Grid {
    #[zbus(property, name = "NRows")]
    fn rows(&self) -> i32 {
        10000
    }
    #[zbus(property, name = "NColumns")]
    fn columns(&self) -> i32 {
        3
    }
    fn get_accessible_at(
        &self,
        row: i32,
        col: i32,
        #[zbus(connection)] conn: &Connection,
    ) -> ObjectRefOwned {
        assert_eq!(row, 9999);
        let owner = if col == 2 {
            ":1.999999".try_into().unwrap()
        } else {
            conn.unique_name().unwrap().to_owned().into_inner()
        };
        ObjectRef::new_owned(
            owner,
            ObjectPath::try_from(if col == 1 { "/password" } else { "/editor" }).unwrap(),
        )
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn direct_table_lookup_checks_owner_and_password() {
    let bus = Bus::new();
    let (conn, _) = fixture(&bus).await;
    let server = conn.object_server();
    server.remove::<Widget, _>("/label").await.unwrap();
    server
        .at("/label", Widget(Role::Table, "Grid", vec![]))
        .await
        .unwrap();
    server.at("/label", Grid).await.unwrap();
    server
        .at(
            "/editor",
            TextField(Arc::new(Mutex::new("42".into())), 0, None),
        )
        .await
        .unwrap();
    let pid = std::process::id().to_string();
    let grid = bus.run(&["find", &pid, "--role", "table"]);
    let id = grid["items"][0]["id"].as_str().unwrap();
    let found = bus.run(&["cell", id, "9999", "0"]);
    assert_eq!(found["item"]["name"], "Message", "{found}");
    assert_eq!(found["rows"], 10000);
    server.remove::<Widget, _>("/button").await.unwrap();
    server
        .at("/button", Widget(Role::Entry, "Target", vec![]))
        .await
        .unwrap();
    let dest = Arc::new(Mutex::new("old".to_owned()));
    server
        .at("/button", UpdatingEditor(dest.clone()))
        .await
        .unwrap();
    server
        .at("/button", TextField(dest.clone(), 0, None))
        .await
        .unwrap();
    let target = bus.run(&["find", &pid, "--name", "Target"]);
    let to = target["items"][0]["id"].as_str().unwrap();
    let from = found["item"]["id"].as_str().unwrap();
    assert_eq!(
        bus.run(&["transfer", from, to, "--expect", "wrong"])["error"],
        "source_mismatch"
    );
    assert_eq!(dest.lock().unwrap().as_str(), "old");
    let transfer = serde_json::json!({"cmd":"transfer","from":id,"row":9999,"column":0,"to":to});
    assert_eq!(
        bus.pipe(&["batch"], &transfer.to_string())[0]["error"],
        "read_only"
    );
    assert_eq!(
        bus.pipe(&["batch", "--control"], &transfer.to_string())[0]["matched"],
        true
    );
    assert_eq!(dest.lock().unwrap().as_str(), "42");
    assert_eq!(bus.run(&["transfer", from, to])["matched"], true);
    assert_eq!(
        bus.run(&["transfer", id, to, "--row", "9999", "--column", "1"])["error"],
        "cell_unavailable"
    );
    let check = serde_json::json!({"cell":{"id":id,"row":9999,"column":0}});
    let checks = serde_json::json!([check, check]);
    let direct = bus.run(&["observe", &checks.to_string()]);
    assert_eq!(direct["readings"][1]["cell"]["text"], "42", "{direct}");
    let batch = serde_json::json!({"cmd":"observe","checks":checks});
    assert_eq!(bus.pipe(&["batch"], &batch.to_string())[0], direct);
    let invalid = serde_json::json!([check, {"cell":{"id":id,"row":9999,"column":1}}]);
    assert_eq!(
        bus.run(&["observe", &invalid.to_string()])["error"],
        "cell_unavailable"
    );
    assert_eq!(
        bus.run(&["cell", found["item"]["id"].as_str().unwrap(), "0", "0"])["error"],
        "not_table"
    );
    for (column, error) in [
        ("1", "cell_unavailable"),
        ("2", "cell_unavailable"),
        ("3", "invalid_cell"),
    ] {
        assert_eq!(bus.run(&["cell", id, "9999", column])["error"], error);
    }
    let rows = bus.pipe(
        &["batch"],
        &serde_json::json!({"cmd":"cell","id":id,"row":9999,"column":0}).to_string(),
    );
    assert_eq!(rows[0], found);
}

#[zbus::interface(name = "org.a11y.atspi.Action")]
impl Recorder {
    fn get_actions(&self) -> Vec<(&str, &str, &str)> {
        vec![
            ("press", "", ""),
            ("open", "", ""),
            ("open", "", ""),
            ("reject", "", ""),
        ]
    }
    fn do_action(&self, index: i32) -> bool {
        if index == 3 {
            return false;
        }
        self.0.lock().unwrap().push(format!("press:{index}"));
        true
    }
}

struct Editor(Recorder);

struct UpdatingEditor(Arc<Mutex<String>>);

struct RenamingEditor(Arc<Mutex<String>>, Recorder);

#[zbus::interface(name = "org.a11y.atspi.EditableText")]
impl RenamingEditor {
    async fn set_text_contents(
        &self,
        value: &str,
        #[zbus(object_server)] server: &zbus::ObjectServer,
    ) -> bool {
        self.1.0.lock().unwrap().push(value.to_owned());
        *self.0.lock().unwrap() = value.to_owned();
        let editor = server.interface::<_, Widget>("/editor").await.unwrap();
        editor.get_mut().await.1 = if value == "first" {
            "Modified"
        } else {
            "Hidden"
        };
        true
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn fill_confirms_only_the_original_focused_editor_after_a_rename() {
    let bus = Bus::new();
    let (conn, log) = fixture(&bus).await;
    let server = conn.object_server();
    server.remove::<Editor, _>("/editor").await.unwrap();
    let editor = server.interface::<_, Widget>("/editor").await.unwrap();
    editor.get_mut().await.1 = "Document";
    let data = Arc::new(Mutex::new(String::new()));
    server
        .at("/editor", RenamingEditor(data.clone(), log.clone()))
        .await
        .unwrap();
    server
        .at("/editor", TextField(data, 0, None))
        .await
        .unwrap();
    let pid = std::process::id().to_string();
    let found = bus.run(&["find", &pid, "--name", "Document"]);
    let original = found["items"][0]["id"].as_str().unwrap();
    let result = bus.run(&["fill", original, "first"]);
    assert_eq!(result["matched"], true, "{result}");
    let renamed = result["refreshed_id"].as_str().unwrap();
    assert_ne!(original, renamed);
    assert_eq!(bus.run(&["read", renamed])["text"], "first");
    assert_eq!(bus.run(&["fill", original, "ignored"])["error"], "stale_id");
    assert_eq!(
        bus.run(&["fill", renamed, "second"])["error"],
        "fill_unverified"
    );
    assert_eq!(*log.0.lock().unwrap(), ["first", "second"]);
}

#[zbus::interface(name = "org.a11y.atspi.EditableText")]
impl UpdatingEditor {
    fn set_text_contents(&self, value: &str) -> bool {
        *self.0.lock().unwrap() = value.to_owned();
        true
    }
}

#[zbus::interface(name = "org.a11y.atspi.EditableText")]
impl Editor {
    fn set_text_contents(&self, value: &str) -> bool {
        self.0.0.lock().unwrap().push(value.to_owned());
        true
    }
}

struct ClientWindow;

#[zbus::interface(name = "org.ydodesk.Windows")]
impl ClientWindow {
    fn request(&self, _data: &str) -> String {
        serde_json::json!({"items":[{
            "id":"7","pid":std::process::id(),"active":true,"actions":[],
            "client_geometry":{"x":-200,"y":28,"width":150,"height":45}
        }]})
        .to_string()
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn client_coordinates() {
    let bus = Bus::new();
    let (conn, log) = fixture(&bus).await;
    conn.request_name("org.gnome.Shell").await.unwrap();
    let server = conn.object_server();
    server
        .at("/org/ydodesk/Windows", ClientWindow)
        .await
        .unwrap();
    assert_eq!(bus.run(&["client-map"])["error"], "layout_unavailable");
    server.at("/window", Focus(log)).await.unwrap();
    let map = bus.run(&["client-map"]);
    assert_eq!(map["offset"], serde_json::json!([-200, 28]), "{map}");
    assert_eq!(map["scale"], serde_json::json!([1.5, 1.5]));
    let rows = bus.pipe(
        &["batch", "--control"],
        r#"{"cmd":"client-map"}
{"cmd":"mouse","kind":"path","points":[[1,2],[100,29]],"space":"client"}"#,
    );
    assert_eq!(rows[0], map);
    assert_eq!(rows[1]["error"], "outside_target");
    assert_eq!(
        bus.run(&["move", "101%", "0", "--space", "client"])["error"],
        "invalid_coordinate"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn sandboxed_desktop_javascript() {
    let bus = Bus::new();
    let (conn, log) = fixture(&bus).await;
    conn.request_name("org.gnome.Shell").await.unwrap();
    let server = conn.object_server();
    server
        .at("/org/ydodesk/Windows", ClientWindow)
        .await
        .unwrap();
    server
        .at(
            "/editor",
            TextField(Arc::new(Mutex::new("ok".into())), 0, None),
        )
        .await
        .unwrap();
    let pid = std::process::id().to_string();
    let js = |s: &str| bus.run(&["js", "--pid", &pid, s]);
    let write = |s: &str| bus.run(&["js", "--write", "--pid", &pid, s]);
    let scope = write(
        "desktop.bind(); desktop.bind(); desktop.refocus(); desktop.waitMs(1); desktop.window()",
    );
    assert_eq!(scope["result"]["pid"], std::process::id(), "{scope}");
    assert_eq!(scope["calls"], 5);
    assert_eq!(js("desktop.bind()")["error"], "read_only");
    assert_eq!(js("desktop.waitMs(1001)")["error"], "js_arguments");
    assert_eq!(
        bus.run(&["js", "--pid", "1", "desktop.window()"])["error"],
        "wrong_app"
    );
    assert_eq!(
        js("desktop.dialog({action:'accept',id:'1:/foreign'})")["error"],
        "wrong_app"
    );
    assert_eq!(write("desktop.key('a')")["error"], "invalid_target");
    for (source, error) in [
        ("desktop.transition('dialog')", "invalid_target"),
        ("desktop.transition('parent')", "target_lost"),
        ("desktop.transition('unknown')", "js_arguments"),
        ("desktop.key(42)", "js_arguments"),
        (
            "desktop.click({button:'left',space:'desktop',x:1,y:2})",
            "js_arguments",
        ),
        ("desktop.click({x:1,y:2})", "js_arguments"),
        ("desktop.strokes({paths:[]})", "invalid_count"),
        (
            "desktop.strokes({paths:[{kind:'path',space:'desktop'}]})",
            "js_arguments",
        ),
    ] {
        let out = write(&format!("desktop.bind(); {source}"));
        assert_eq!(out["error"], error, "{source} => {out}");
    }
    assert_eq!(bus.pipe(&["js", "-"], "2+3")[0]["result"], 5);
    assert_eq!(js("")["error"], "invalid_script");
    assert_eq!(js("throw 'private'")["error"], "js_exception");
    assert_eq!(js("Promise.resolve(1)")["error"], "js_async_unsupported");
    assert_eq!(js("1n")["error"], "js_result");
    assert_eq!(js("'x'.repeat(70000)")["error"], "js_result_limit");
    assert_eq!(
        js("[typeof process,typeof require,typeof fetch]")["result"],
        serde_json::json!(["undefined", "undefined", "undefined"])
    );
    assert_eq!(
        js("desktop.getByRole('button')")["error"],
        "ambiguous_target"
    );
    server.remove::<Widget, _>("/window").await.unwrap();
    server
        .at(
            "/window",
            Widget(Role::Window, "Sample", vec!["/button", "/editor"]),
        )
        .await
        .unwrap();
    let read = js(
        "const e=desktop.getByRole('entry',{name:'Message'}); [e.inspect().role,e.waitFor({state:'focused'}).matched,e.read().text]",
    );
    assert_eq!(
        read["result"],
        serde_json::json!(["entry", true, "ok"]),
        "{read}"
    );
    assert_eq!(read["calls"], 4);
    let quick = include_str!("../../prompts/SKILL.md")
        .split("ydodesk js '")
        .nth(1)
        .unwrap()
        .split("'\n")
        .next()
        .unwrap();
    let found = js(quick);
    assert_eq!(found["calls"], 1, "{found}");
    assert!(found["result"]["items"].is_array());
    let snippet = include_str!("../../skills/js.md")
        .split("```js\n")
        .nth(1)
        .unwrap()
        .split("```")
        .next()
        .unwrap();
    let answer = bus.run(&["js", "--pid", &pid, "--write", snippet]);
    assert_eq!(answer["result"], true, "{answer}");
    assert_eq!(answer["calls"], 3);
    let bind = serde_json::json!([{"cmd":"ui","active":true,"regions":true,"as":"screen"},{"cmd":"target","window":"$screen.window"}]);
    assert_eq!(
        bus.run(&["transaction", &bind.to_string()])["result"]["bound"],
        true
    );
    // Same fixture, predicate and PID for separate reads and the documented local branch.
    let query = serde_json::json!({"cmd":"find","pid":std::process::id(),"role":"entry","name":"Message","exact":true});
    let found = bus.pipe(&["batch"], &query.to_string()).remove(0);
    let field = found["items"][0]["id"].as_str().unwrap();
    let read = serde_json::json!({"cmd":"read","id":field});
    let wait = serde_json::json!({"cmd":"wait","id":field,"text":"ok","timeout_ms":1200});
    let results = bus.pipe(&["batch"], &format!("{read}\n{wait}"));
    assert_eq!(results[0]["text"], "ok");
    assert_eq!(results[1]["matched"], answer["result"]);
    if std::env::var_os("YDODESK_MEASURE").is_some() {
        let script =
            serde_json::json!({"cmd":"js","write":true,"pid":std::process::id(),"source":snippet});
        let result = bus.pipe(&["batch", "--control"], &script.to_string());
        assert_eq!(result[0], answer);
        println!(
            "SYNTHETIC {}",
            serde_json::json!({"separate":[[query,read,wait],[found,results[0],results[1]]],"js":[[script],result]})
        );
    }
    assert_eq!(
        js("desktop.getByRole('entry').fill('blocked')")["error"],
        "read_only"
    );
    assert_eq!(
        js("desktop.getByRole('slider')")["error"],
        "element_not_found"
    );
    assert_eq!(js("desktop.find({pid:42})")["error"], "js_arguments");
    assert_eq!(js("desktop.element('42:foreign')")["error"], "wrong_app");
    assert_eq!(
        js("desktop.getByRole('button').click()")["error"],
        "read_only"
    );
    assert_eq!(
        js("desktop.getByRole('entry').setValue(3)")["error"],
        "read_only"
    );
    assert!(log.0.lock().unwrap().is_empty());
    let action=bus.run(&["js","--write","const e=desktop.getByRole('entry'); e.focus(); e.fill('abc'); desktop.getByRole('button').act('press')"]);
    assert_eq!(action["result"]["accepted"], true, "{action}");
    assert_eq!(*log.0.lock().unwrap(), ["focus", "abc", "press:0"]);
    let rows = bus.pipe(
        &["batch"],
        r#"{"cmd":"js","source":"desktop.ui({all:true}).items[3][0]"}
{"cmd":"js","source":"desktop.element('@4').read({limit:1}).text"}"#,
    );
    assert_eq!(rows[1]["result"], "o", "{rows:?}");
    assert_eq!(js("desktop.find({role:'entry'}).items.length")["result"], 1);
    assert_eq!(
        js("for(let i=0;i<33;i++)desktop.element('42:fake')")["error"],
        "wrong_app"
    );
    assert_eq!(
        js("const id=desktop.getByRole('entry').id; for(let i=0;i<33;i++)desktop.element(id)")["error"],
        "js_call_limit"
    );
}

struct Focus(Recorder);

struct Tile;
#[zbus::interface(name = "org.a11y.atspi.Component")]
impl Tile {
    fn get_extents(&self, _coordinates: u32) -> (i32, i32, i32, i32) {
        (1, 5, 1, 2)
    }
}

struct ActiveFrame;
#[zbus::interface(name = "org.ydodesk.Windows")]
impl ActiveFrame {
    fn request(&self, _data: &str) -> String {
        serde_json::json!({"items":[{"id":"7","pid":std::process::id(),"active":true,"actions":[],"client_geometry":{"x":-100,"y":20,"width":100,"height":30}}]}).to_string()
    }
}

pub(super) async fn capture_fixture(bus: &Bus) -> Connection {
    let (conn, log) = fixture(bus).await;
    conn.request_name("org.gnome.Shell").await.unwrap();
    let server = conn.object_server();
    server
        .at("/org/ydodesk/Windows", ActiveFrame)
        .await
        .unwrap();
    server.at("/window", Focus(log)).await.unwrap();
    server.remove::<Widget, _>("/button").await.unwrap();
    server
        .at("/button", Widget(Role::Panel, "Tile", vec![]))
        .await
        .unwrap();
    server.at("/button", Tile).await.unwrap();
    conn
}

#[zbus::interface(name = "org.a11y.atspi.Component")]
impl Focus {
    fn get_extents(&self, coordinates: u32) -> (i32, i32, i32, i32) {
        assert!(coordinates <= 1);
        (4, 8, 100, 30)
    }
    fn grab_focus(&self) -> bool {
        self.0.0.lock().unwrap().push("focus".into());
        true
    }
}

struct TextField(Arc<Mutex<String>>, i32, Option<(i32, i32)>);

#[zbus::interface(name = "org.a11y.atspi.Text")]
impl TextField {
    #[zbus(property)]
    fn caret_offset(&self) -> i32 {
        self.1
    }
    fn set_caret_offset(&mut self, offset: i32) -> bool {
        self.1 = offset;
        true
    }
    fn get_n_selections(&self) -> i32 {
        i32::from(self.2.is_some())
    }
    fn add_selection(&mut self, start: i32, end: i32) -> bool {
        assert_eq!(self.2, None);
        self.2 = Some((start, end));
        true
    }
    fn set_selection(&mut self, index: i32, start: i32, end: i32) -> bool {
        assert_eq!(index, 0);
        assert!(self.2.is_some());
        self.2 = Some((start, end));
        true
    }
    #[zbus(property)]
    fn character_count(&self) -> i32 {
        self.0.lock().unwrap().chars().count() as i32
    }

    fn get_text(&self, start: i32, end: i32) -> String {
        let contents = self.0.lock().unwrap();
        assert!(start >= 0 && end > start && end <= contents.chars().count() as i32);
        assert!(end - start <= 4096);
        contents
            .chars()
            .skip(start as usize)
            .take((end - start) as usize)
            .collect()
    }
}

struct RgbMeter(f64);

#[zbus::interface(name = "org.a11y.atspi.Value")]
impl RgbMeter {
    #[zbus(property)]
    fn current_value(&self) -> f64 {
        self.0
    }
    #[zbus(property)]
    fn set_current_value(&mut self, value: f64) {
        // Simulate an application correcting a channel after a successful write.
        self.0 = if value == 254.0 { 253.0 } else { value };
    }
    #[zbus(property)]
    fn minimum_value(&self) -> f64 {
        0.0
    }
    #[zbus(property)]
    fn maximum_value(&self) -> f64 {
        255.0
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn rgb_channel_preflight_and_readback() {
    let bus = Bus::new();
    let (conn, _log) = fixture(&bus).await;
    let server = conn.object_server();
    for (path, name) in [("/button", "R"), ("/editor", "G"), ("/label", "B")] {
        server.remove::<Widget, _>(path).await.unwrap();
        server
            .at(path, Widget(Role::Slider, name, vec![]))
            .await
            .unwrap();
        server.at(path, RgbMeter(0.0)).await.unwrap();
    }
    server.at("/slider", Meter(1.0)).await.unwrap();
    let pid = std::process::id().to_string();
    let id = |name| {
        bus.run(&["find", &pid, "--name", name, "--exact"])["items"][0]["id"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    let (red, green, blue, other) = (id("R"), id("G"), id("B"), id("Volume"));
    let request = |b: &str, set: &str| {
        serde_json::json!({
            "cmd":"color", "red":red, "green":green, "blue":b, "set":set
        })
        .to_string()
    };
    let write = |b, set| bus.pipe(&["batch", "--control"], &request(b, set))[0].clone();
    assert_eq!(write(&red, "#010203")["error"], "invalid_target");
    assert_eq!(write(&other, "#010203")["error"], "invalid_rgb_range");
    for malformed in ["001122", "#+12345", "#fff", "#0066zz"] {
        assert_eq!(write(&blue, malformed)["error"], "invalid_color");
    }
    let read = || bus.run(&["color", "--red", &red, "--green", &green, "--blue", &blue]);
    assert_eq!(read(), serde_json::json!({"hex":"#000000"}));
    assert_eq!(
        bus.pipe(&["batch"], &request(&blue, "#ff1234"))[0]["error"],
        "read_only"
    );
    assert_eq!(
        write(&blue, "#ff1203"),
        serde_json::json!({"hex":"#FF1203","matched":true})
    );
    assert_eq!(
        write(&blue, "#00FE01"),
        serde_json::json!({"hex":"#00FD01","matched":false})
    );
    assert_eq!(read()["hex"], "#00FD01");
    let checked = |expect: &str, set: Option<&str>| {
        let line = serde_json::json!({"cmd":"color", "red":red, "green":green,
            "blue":blue,"expect":expect,"set":set});
        bus.pipe(&["batch", "--control"], &line.to_string())[0].clone()
    };
    assert_eq!(checked("#00fd01", None)["matched"], true);
    assert_eq!(checked("#123456", Some("#000000"))["matched"], false);
    assert_eq!(read()["hex"], "#00FD01");
    assert_eq!(checked("#00fd01", Some("#00FD01"))["matched"], true);
    let script = format!("desktop.color({{red:'{red}',green:'{green}',blue:'{blue}'}}).hex");
    assert_eq!(
        bus.run(&["js", "--pid", &pid, &script])["result"],
        "#00FD01"
    );
}

struct Meter(f64);

#[zbus::interface(name = "org.a11y.atspi.Value")]
impl Meter {
    #[zbus(property)]
    fn current_value(&self) -> f64 {
        self.0
    }
    #[zbus(property)]
    fn set_current_value(&mut self, value: f64) {
        self.0 = (value * 2.0).round() / 2.0;
    }
    #[zbus(property)]
    fn minimum_value(&self) -> f64 {
        0.0
    }
    #[zbus(property)]
    fn maximum_value(&self) -> f64 {
        10.0
    }
    #[zbus(property)]
    fn minimum_increment(&self) -> f64 {
        0.5
    }
}

async fn fixture(bus: &Bus) -> (Connection, Recorder) {
    let conn = bus.connect().await;
    screen(&conn, false).await;
    for name in ["org.a11y.Bus", "org.a11y.atspi.Registry"] {
        conn.request_name(name).await.unwrap();
    }
    let s = conn.object_server();
    s.at("/org/a11y/bus", Address(bus.address.clone()))
        .await
        .unwrap();
    s.at("/org/a11y/bus", Status).await.unwrap();
    for (path, role, name, children) in [
        (
            "/org/a11y/atspi/accessible/root",
            Role::DesktopFrame,
            "registry",
            vec!["/app"],
        ),
        ("/app", Role::Application, "Fixture", vec!["/window"]),
        (
            "/window",
            Role::Window,
            "Private title",
            vec![
                "/button",
                "/editor",
                "/password",
                "/label",
                "/slider",
                "/app",
            ],
        ),
        ("/button", Role::Button, "Сохранить", vec![]),
        ("/editor", Role::Entry, "Message", vec![]),
        ("/password", Role::PasswordText, "Never read", vec![]),
        ("/label", Role::Label, "Disabled", vec![]),
        ("/slider", Role::Slider, "Volume", vec![]),
    ] {
        s.at(path, Widget(role, name, children)).await.unwrap();
    }
    let log = Recorder::default();
    s.at("/button", log.clone()).await.unwrap();
    s.at("/editor", Editor(log.clone())).await.unwrap();
    s.at("/editor", Focus(log.clone())).await.unwrap();
    (conn, log)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn editor_search_visits_content_before_menu_fields() {
    let bus = Bus::new();
    let (conn, _) = fixture(&bus).await;
    let server = conn.object_server();
    server.remove::<Widget, _>("/window").await.unwrap();
    for (path, role, name, children) in [
        ("/window", Role::Window, "Document", vec!["/menu", "/pane"]),
        ("/menu", Role::MenuBar, "Menu", vec!["/filter"]),
        ("/filter", Role::Entry, "Filter", vec![]),
        ("/pane", Role::Panel, "Pane", vec!["/editor"]),
    ] {
        server.at(path, Widget(role, name, children)).await.unwrap();
    }
    let pid = std::process::id().to_string();
    let result = bus.run(&[
        "ui",
        "--pid",
        &pid,
        "--all",
        "--editable",
        "--fields",
        "name",
    ]);
    assert_eq!(result["items"][0]["name"], "Message", "{result}");
    assert_eq!(result["items"][1]["name"], "Filter");
    let named = bus.run(&[
        "ui",
        "--pid",
        &pid,
        "--all",
        "--fields",
        "name",
        "--names",
        "Missing,Filter",
        "--limit",
        "1",
    ]);
    assert_eq!(named["items"][0]["name"], "Filter");
    assert_eq!(named["partial"], false);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn folded_palette_and_icon_hints() {
    let bus = Bus::new();
    let (conn, _) = fixture(&bus).await;
    let s = conn.object_server();
    s.remove::<Widget, _>("/button").await.unwrap();
    s.at("/button", Widget(Role::Button, "", vec![]))
        .await
        .unwrap();
    s.remove::<Widget, _>("/label").await.unwrap();
    let mut cells = Vec::new();
    for i in 0..96 {
        let path: &'static str = Box::leak(format!("/tile{i}").into_boxed_str());
        s.at(path, Widget(Role::TableCell, "Swatch", vec![]))
            .await
            .unwrap();
        cells.push(path);
    }
    s.at("/label", Widget(Role::Table, "Grid", cells))
        .await
        .unwrap();
    let pid = std::process::id().to_string();
    let ui = |extra: &[&str]| {
        bus.run(&[&["ui", "--all", "--limit", "200", "--pid", &pid][..], extra].concat())
    };
    let full = ui(&[]);
    let brief = ui(&["--brief"]);
    assert_eq!(brief["partial"], true);
    assert!(
        brief["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r[4]["folded"] == true)
    );
    assert!(full.to_string().len() > 5 * brief.to_string().len());
    let compact = ui(&["--compact"]);
    assert_eq!(compact["partial"], true);
    assert!(
        compact["partial_reasons"]
            .to_string()
            .contains("token_budget")
    );
    assert!(compact.to_string().len() <= 960);
    let hint = ui(&["--compact", "--role", "button", "--fields", "hint"]);
    assert_eq!(hint["items"][0]["hint"], "Save a copy");
    let buttons = ui(&["--brief", "--role", "button"]);
    let row = &buttons["items"][0];
    assert_eq!(row[3], "");
    assert_eq!(row[4]["hint"], "Save a copy");
    assert_eq!(row[4]["hint_source"], "description");
    println!(
        "palette bytes full={} brief={} buttons={}",
        full.to_string().len(),
        brief.to_string().len(),
        buttons.to_string().len()
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn compact_session_and_script() {
    let bus = Bus::new();
    let (conn, log) = fixture(&bus).await;
    let pid = std::process::id();
    let p = pid.to_string();
    let ui = serde_json::json!({"cmd":"ui","pid":pid,"all":true,"bounds":true,"limit":200});
    let small = bus.run(&["ui", "--pid", &p, "--compact", "--all"]);
    assert!(!small.to_string().contains("actions"), "{small}");
    let detailed = bus.run(&[
        "ui",
        "--pid",
        &p,
        "--compact",
        "--all",
        "--token-budget",
        "4096",
    ]);
    assert!(detailed.to_string().contains("actions"), "{detailed}");
    let batch = bus.pipe(
        &["batch", "--compact"],
        &format!("{ui}\n{{\"cmd\":\"snapshot-diff\"}}"),
    );
    assert!(batch[0].to_string().contains("window_rect"));
    assert_eq!(batch[1]["changed"], serde_json::json!([]));
    let map = bus.run(&["ui", "--pid", &p, "--all", "--regions"]);
    assert!(
        map["regions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r[1] == "window" && r[2].as_i64().unwrap() > 0),
        "{map}"
    );
    let query = serde_json::json!({"cmd":"ui","pid":pid,"all":true,"roles":["entry","button"],"interfaces":["EditableText","Text"],"fields":["name","role"],"limit":1});
    let result = bus.pipe(
        &["batch"],
        &format!("{query}\n{{\"cmd\":\"snapshot-diff\"}}\n{{\"cmd\":\"inspect\",\"id\":\"@1\"}}"),
    );
    assert_eq!(result[0]["items"][0]["role"], "entry", "{result:?}");
    assert_eq!(result[1]["changed"], serde_json::json!([]));
    assert_eq!(result[2]["name"], "Message");
    let budget = bus.run(&["ui", "--pid", &p, "--all", "--token-budget", "50"]);
    assert_eq!(budget["partial"], true);
    assert!(
        budget["partial_reasons"]
            .as_array()
            .unwrap()
            .iter()
            .any(|s| s == "token_budget")
    );
    assert!(budget.to_string().len() <= 150);
    assert_eq!(
        bus.run(&["ui", "--pid", &p, "--interfaces", "bogus"])["error"],
        "invalid_interface"
    );
    assert_eq!(
        bus.run(&["ui", "--pid", &p, "--token-budget", "0"])["error"],
        "invalid_limit"
    );
    assert_eq!(
        bus.run(&["ui", "--pid", &p, "--regions", "--fields", "name"])["error"],
        "invalid_target"
    );
    let conditional = serde_json::json!([{"cmd":"find","pid":pid,"name":"Absent item","as":"row"},{"cmd":"status","if":"row"},{"cmd":"status","if_not":"row"}]);
    assert_eq!(
        bus.run(&["script", &conditional.to_string()])["error"],
        "incomplete_inventory"
    );
    let bad = serde_json::json!([{"cmd":"status","if":"a","if_not":"b"}]);
    assert_eq!(
        bus.run(&["script", &bad.to_string()])["error"],
        "invalid_script"
    );
    assert!(bus.run(&["ui", "--pid", &p, "--limit", "200"])["items"].is_array());
    let selected = bus.run(&[
        "ui",
        "--pid",
        &p,
        "--all",
        "--editable",
        "--focused",
        "--fields",
        "name",
        "--limit",
        "1",
    ]);
    assert_eq!(
        selected["items"],
        serde_json::json!([{"id":"@1","name":"Message"}])
    );
    assert_eq!(
        bus.run(&["ui", "--pid", &p, "--active-dialog"])["error"],
        "dialog_not_found"
    );
    let projection = serde_json::json!({"cmd":"ui","pid":pid,"all":true,"fields":["name","states","parent","role","editable"],"focused":true});
    let mut delta = projection.clone();
    delta["diff"] = true.into();
    let reduced = bus.pipe(&["batch"], &format!("{projection}\n{delta}"));
    assert_eq!(
        reduced[0]["items"][0]["states"],
        serde_json::json!(["focused"])
    );
    assert_eq!(reduced[1]["changed"], serde_json::json!([]));
    let interactive = serde_json::json!({"cmd":"ui","pid":pid,"interactive_only":true,"all":true,"fields":["name","role"],"limit":2});
    let observed = bus.pipe(
        &["batch"],
        &format!("{interactive}\n{{\"cmd\":\"snapshot-diff\"}}"),
    );
    assert_eq!(observed[0]["items"][0]["role"], "button");
    assert_eq!(observed[0]["items"][1]["role"], "entry");
    assert_eq!(observed[1]["changed"], serde_json::json!([]));
    assert!(observed[1].get("removed").is_none());
    assert_eq!(bus.run(&["snapshot-diff"])["error"], "snapshot_required");
    let packed = bus.run(&[
        "ui",
        "--compact",
        "--pid",
        &p,
        "--all",
        "--fields",
        "role,name",
    ]);
    assert_eq!(
        packed["columns"],
        serde_json::json!(["id", "name", "role"]),
        "{packed}"
    );
    assert_eq!(packed["items"][0][0], "@1");
    assert_eq!(
        bus.pipe(&["batch", "--compact"], &interactive.to_string())[0]["items"][0][2],
        "button"
    );
    let mut diff = ui.clone();
    diff["diff"] = serde_json::json!(true);
    let rows = bus.pipe(
        &["batch"],
        &format!("{ui}\n{diff}\n{{\"cmd\":\"inspect\",\"id\":\"@4\"}}"),
    );
    assert_eq!(rows[0]["items"][3][1], "@2", "{rows:?}");
    assert_eq!(rows[1]["changed"], serde_json::json!([]));
    assert_eq!(rows[2]["name"], "Message");
    let id = rows[2]["id"].as_str().unwrap();
    let conditional = serde_json::json!([{"cmd":"find","pid":pid,"within":id,"name":"Absent item","as":"row"},{"cmd":"status","if":"row"},{"cmd":"status","if_not":"row"}]);
    let result = bus.run(&["script", &conditional.to_string()]);
    assert_eq!(result["executed"], 2, "{result}");
    assert_eq!(
        bus.run(&["move", "100", "0", "--space", &format!("element:{id}")])["error"],
        "layout_unavailable"
    );
    let window = bus.run(&["find", &p, "--role", "window"])["items"][0]["id"].clone();
    conn.object_server()
        .remove::<Widget, _>("/window")
        .await
        .unwrap();
    conn.object_server()
        .at(
            "/window",
            Widget(Role::Window, "Renamed", vec!["/button", "/editor"]),
        )
        .await
        .unwrap();
    assert_eq!(
        bus.run(&["inspect", window.as_str().unwrap()])["name"],
        "Renamed"
    );
    let script = serde_json::json!([
        {"cmd":"find","pid":pid,"name":"Сохранить","as":"save"},
        {"cmd":"act","id":"$save","action":"press","if":"$save"},
        {"cmd":"find","pid":pid,"name":"missing","as":"none"},
        {"cmd":"focus","id":"$none","if":"$none"},
        {"cmd":"wait","pid":pid,"appeared":true,"role":"entry","as":"field"},
        {"cmd":"inspect","id":"$field"}
    ]);
    let out = bus.run(&["script", &script.to_string()]);
    assert_eq!(out["executed"], 5, "{out}");
    assert_eq!(log.0.lock().unwrap().len(), 1);
    assert_eq!(
        bus.run(&["wait", "--pid", &p, "--idle", "30"])["matched"],
        true
    );
    assert_eq!(
        bus.run(&[
            "wait",
            "--changed",
            window.as_str().unwrap(),
            "--timeout-ms",
            "200"
        ])["error"],
        "condition_timeout"
    );
    assert_eq!(
        bus.run(&["wait", "--closed", &id.replace("/editor", "/old")])["matched"],
        true
    );
    assert_eq!(
        bus.run(&["wait", "--pid", &p, "--dialog", "--timeout-ms", "150"])["error"],
        "condition_timeout"
    );
    assert_eq!(
        bus.run(&["wait", "--appeared", "--dialog"])["error"],
        "invalid_condition"
    );
    assert_eq!(
        bus.run(&["ui", "--pid", &p, "--diff"])["error"],
        "snapshot_required"
    );
    assert_eq!(bus.run(&["inspect", "@4"])["error"], "stale_id");
    let rows = bus.pipe(&["batch"], &format!("{ui}\n{diff}"));
    assert_eq!(rows[1]["removed"], serde_json::json!([]));
    let button = bus.run(&["find", &p, "--role", "button"])["items"][0]["id"].clone();
    let worker = tokio::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_millis(220)).await;
        let server = conn.object_server();
        server
            .at("/dialog", Widget(Role::Dialog, "Prompt", vec![]))
            .await
            .unwrap();
        server.remove::<Widget, _>("/app").await.unwrap();
        server
            .at(
                "/app",
                Widget(Role::Application, "Fixture", vec!["/window", "/dialog"]),
            )
            .await
            .unwrap();
        conn
    });
    let response = bus.run(&["act", button.as_str().unwrap(), "press", "--expect-dialog"]);
    assert_eq!(response["verified"], true, "{response}");
    let _conn = worker.await.unwrap();
    let dialog = bus.run(&[
        "ui",
        "--pid",
        &p,
        "--all",
        "--active-dialog",
        "--fields",
        "role,name",
    ]);
    assert_eq!(dialog["items"][0]["name"], "Prompt", "{dialog}");
    let server = _conn.object_server();
    for (name, modal) in [
        ("Warning", false),
        ("Confirm", true),
        ("Orphan", false),
        ("Sibling", true),
    ] {
        server.remove::<Widget, _>("/dialog").await.unwrap();
        server
            .at("/dialog", Widget(Role::Alert, name, vec![]))
            .await
            .unwrap();
        let alert = bus.run(&["ui", "--pid", &p, "--all", "--active-dialog"]);
        if modal {
            assert_eq!(alert["items"][0][2], "alert", "{alert}");
            let wait = bus.run(&["wait", "--pid", &p, "--dialog", "--name", name]);
            assert_eq!(wait["matched"], true, "{wait}");
        } else {
            assert_eq!(alert["error"], "dialog_not_found");
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn read_content_across_transports() {
    let bus = Bus::new();
    let (conn, _log) = fixture(&bus).await;
    let contents = Arc::new(Mutex::new("Я🌍五!".to_owned()));
    conn.object_server()
        .at("/editor", TextField(contents.clone(), 0, None))
        .await
        .unwrap();
    conn.object_server().at("/label", Meter(2.5)).await.unwrap();
    let pid = std::process::id().to_string();
    let all = bus.run(&["find", &pid]);
    assert!(!all.to_string().contains("Я🌍"));
    let item = |path: &str| {
        all["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row["id"].as_str().unwrap().ends_with(path))
            .unwrap()
    };
    let editor = item("/editor")["id"].as_str().unwrap();
    let label = item("/label")["id"].as_str().unwrap();
    let changed = contents.clone();
    let update = tokio::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        *changed.lock().unwrap() = "updated".into();
    });
    assert_eq!(bus.run(&["wait", "--changed", editor])["matched"], true);
    update.await.unwrap();
    *contents.lock().unwrap() = "Я🌍五!".into();
    assert_eq!(item("/editor")["readable"], serde_json::json!(["text"]));
    assert_eq!(item("/label")["readable"], serde_json::json!(["value"]));
    assert_eq!(
        bus.run(&["wait", editor, "--state", "focused"])["matched"],
        true
    );
    assert_eq!(
        bus.run(&["wait", editor, "--text", "Я🌍五!"]),
        serde_json::json!({"matched":true})
    );
    assert_eq!(
        bus.run(&["wait", editor, "--text", "Я🌍", "--timeout-ms", "80"])["error"],
        "condition_timeout"
    );
    assert_eq!(bus.run(&["wait", label, "--value", "2.5"])["matched"], true);
    assert_eq!(
        bus.run(&["wait", label, "--text", "2.5"])["error"],
        "not_readable"
    );
    assert_eq!(
        bus.run(&["wait", editor, "--value", "NaN"])["error"],
        "invalid_condition"
    );
    assert_eq!(
        bus.run(&["wait", editor, "--text", "", "--state", "enabled"])["error"],
        "invalid_condition"
    );
    assert_eq!(
        bus.run(&["wait", editor, "--state", "focused", "--timeout-ms", "5000"])["error"],
        "invalid_timeout"
    );
    assert_eq!(
        bus.run(&["read", editor, "--offset", "1", "--limit", "2"]),
        serde_json::json!({"text":"🌍五","offset":1,"characters":4,"truncated":true})
    );
    assert_eq!(bus.run(&["read", editor, "--offset", "4"])["text"], "");
    assert_eq!(
        bus.run(&["read", editor, "--offset", "5"])["error"],
        "invalid_offset"
    );
    for limit in ["0", "4097"] {
        assert_eq!(
            bus.run(&["read", editor, "--limit", limit])["error"],
            "invalid_limit"
        );
    }
    assert_eq!(
        bus.run(&["read", item("/button")["id"].as_str().unwrap()])["error"],
        "not_readable"
    );
    for path in ["/password", "/label"] {
        assert_eq!(
            bus.run(&["read", &editor.replace("/editor", path)])["error"],
            "stale_id"
        );
    }
    let rows = bus.pipe(
        &["batch"],
        &format!(
            "{}\n{}",
            serde_json::json!({"cmd":"read","id":editor}),
            serde_json::json!({"cmd":"read","id":label})
        ),
    );
    assert_eq!(rows[0]["text"], "Я🌍五!");
    assert_eq!(
        rows[1],
        serde_json::json!({"value":2.5,"min":0.0,"max":10.0,"step":0.5})
    );
    *contents.lock().unwrap() = "ü".repeat(5000);
    let page = bus.run(&["read", editor]);
    assert_eq!(page["text"].as_str().unwrap().chars().count(), 512);
    assert_eq!(page["truncated"], true);
    contents.lock().unwrap().clear();
    assert_eq!(bus.run(&["read", editor])["text"], "");
    let update = std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(95));
        *contents.lock().unwrap() = "ready".to_owned();
    });
    let condition = serde_json::json!({"cmd":"wait","id":editor,"text":"ready"});
    let observed = bus.pipe(&["batch"], &condition.to_string());
    update.join().unwrap();
    assert_eq!(observed[0], serde_json::json!({"matched":true}));
    super::check_mcp(Some((&bus, label)));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn targeted_text_and_numeric_controls() {
    let bus = Bus::new();
    let (conn, _log) = fixture(&bus).await;
    conn.object_server()
        .at(
            "/editor",
            TextField(Arc::new(Mutex::new("こんにちは".to_owned())), 0, None),
        )
        .await
        .unwrap();
    conn.object_server()
        .at("/slider", Meter(0.0))
        .await
        .unwrap();
    let pid = std::process::id().to_string();
    let all = bus.run(&["find", &pid]);
    let id = |role: &str| {
        all["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row["role"] == role)
            .unwrap()["id"]
            .as_str()
            .unwrap()
    };
    let (entry, slider) = (id("entry"), id("slider"));
    let server = conn.object_server();
    server.remove::<Widget, _>("/label").await.unwrap();
    server
        .at("/label", Widget(Role::Entry, "Hidden", vec![]))
        .await
        .unwrap();
    let hidden = bus.run(&["find", &pid, "--name", "Hidden"]);
    let hidden = hidden["items"][0]["id"].as_str().unwrap();
    assert_eq!(
        bus.run(&["text", hidden, "ignored"])["error"],
        "element_not_showing"
    );
    server.remove::<Widget, _>("/label").await.unwrap();
    server
        .at("/label", Widget(Role::Slider, "Channel", vec![]))
        .await
        .unwrap();
    server.at("/label", Meter(1.0)).await.unwrap();
    let second = bus.run(&["find", &pid, "--name", "Channel"]);
    let channel = second["items"][0]["id"].as_str().unwrap();
    assert_eq!(
        bus.run(&["values", slider, channel, "--set", "1,12"])["error"],
        "invalid_value"
    );
    assert_eq!(
        bus.run(&["values", slider, channel])["values"],
        serde_json::json!([0.0, 1.0])
    );
    assert_eq!(
        bus.run(&["values", slider, channel, "--set", "1"])["error"],
        "invalid_count"
    );
    assert_eq!(
        bus.run(&["values", slider, slider])["error"],
        "invalid_target"
    );
    assert_eq!(
        bus.run(&["values", slider, channel, "--set", "2.25,4"]),
        serde_json::json!({"values":[2.5,4.0],"matched":false})
    );
    let group = serde_json::json!({"cmd":"values","ids":[slider,channel],"set":[2,1]}).to_string();
    assert_eq!(bus.pipe(&["batch"], &group)[0]["error"], "read_only");
    assert_eq!(
        bus.pipe(&["batch", "--control"], &group)[0]["matched"],
        true
    );
    let checks = serde_json::json!([{"id":slider,"value":2.0},{"id":entry,"state":"focused"},{"id":entry,"text":"こんにちは"}]);
    assert_eq!(bus.run(&["expect", &checks.to_string()])["matched"], true);
    let observations = serde_json::json!([{"text":entry},{"value":slider},{"focused":entry}]);
    let observed = bus.run(&["observe", &observations.to_string()]);
    assert_eq!(
        observed["readings"][0]["text"]["text"], "こんにちは",
        "{observed}"
    );
    assert_eq!(observed["readings"][1]["value"], 2.0);
    assert_eq!(observed["readings"][2]["focused"], true);
    let script = serde_json::json!([{"cmd":"find","pid":std::process::id(),"within":entry,"role":"entry","as":"e"},{"cmd":"observe","checks":[{"focused":"$e"}]}]);
    assert_eq!(
        bus.run(&["script", &script.to_string()])["result"]["readings"][0]["focused"],
        true
    );
    // This fixture acknowledges edits without applying them.
    let attempt = serde_json::json!({"cmd":"fill","id":entry,"value":"changed","timeout_ms":80});
    let readback = serde_json::json!({"cmd":"read","id":entry});
    let review = bus.pipe(
        &["batch", "--control", "--interactive"],
        &format!("{attempt}\n{readback}\n{attempt}\n{readback}"),
    );
    assert_eq!(review[0]["accepted"], true);
    assert_eq!(review[0]["effect_verified"], false);
    assert_eq!(review[0]["retry_safe"], false);
    assert_eq!(review[1]["text"], "こんにちは");
    assert_eq!(review[2]["error"], "recovery_required");
    assert_eq!(review[3], review[1]);
    assert_eq!(
        bus.run(&["fill", entry, "edited", "--timeout-ms", "80"])["error"],
        "fill_unverified"
    );
    assert_eq!(
        bus.run(&["fill", entry, "edited", "--timeout-ms", "0"])["error"],
        "invalid_timeout"
    );
    assert_eq!(
        bus.run(&["fill", entry, &"a".repeat(4097)])["error"],
        "invalid_condition"
    );
    let excess = vec![serde_json::json!({"id":slider,"value":2}); 16];
    assert_eq!(
        bus.run(&[
            "fill",
            entry,
            "edited",
            "--checks",
            &serde_json::json!(excess).to_string()
        ])["error"],
        "invalid_count"
    );
    server.remove::<Editor, _>("/editor").await.unwrap();
    server.remove::<TextField, _>("/editor").await.unwrap();
    let contents = Arc::new(Mutex::new(String::new()));
    server
        .at("/editor", UpdatingEditor(contents.clone()))
        .await
        .unwrap();
    server
        .at("/editor", TextField(contents.clone(), 0, None))
        .await
        .unwrap();
    assert_eq!(
        bus.run(&["fill", entry, "edited"])["effect_verified"],
        false
    );
    let fill = serde_json::json!({"cmd":"fill","id":entry,"value":"こんにちは","checks":[{"id":slider,"value":2.0}]}).to_string();
    assert_eq!(bus.pipe(&["batch"], &fill)[0]["error"], "read_only");
    assert_eq!(contents.lock().unwrap().as_str(), "edited");
    assert_eq!(
        bus.pipe(&["batch", "--control"], &fill)[0],
        serde_json::json!({"accepted":true,"matched":true,"effect_verified":true})
    );
    let fail_fill = serde_json::json!({"cmd":"transaction","steps":[{"cmd":"fill","id":entry,"value":"こんにちは","checks":[{"id":slider,"value":8.0}],"timeout_ms":100},{"cmd":"set-value","id":slider,"value":8}]});
    assert_eq!(
        bus.run(&["transaction", &fail_fill["steps"].to_string()])["error"],
        "fill_unverified"
    );
    let invalid = serde_json::json!([{"cmd":"set-value","id":slider,"value":8},{"cmd":"expect","checks":[{"id":entry,"state":"focused","text":"x"}]}]);
    assert_eq!(
        bus.run(&["transaction", &invalid.to_string()]),
        serde_json::json!({"error":"invalid_condition","executed":0,"step":2})
    );
    let fail = serde_json::json!({"cmd":"transaction","steps":[{"cmd":"expect","checks":checks},{"cmd":"expect","checks":[{"id":slider,"value":0}],"timeout_ms":100},{"cmd":"set-value","id":slider,"value":8}]});
    assert_eq!(
        bus.pipe(&["batch", "--control"], &fail.to_string())[0],
        serde_json::json!({"error":"condition_timeout","line":1,"step":2,"executed":1})
    );
    let retry = bus.pipe(
        &["batch", "--control", "--interactive"],
        &format!("{fail}\n{{\"cmd\":\"status\"}}"),
    );
    assert_eq!(retry[0]["continuing"], true);
    assert_eq!(retry.len(), 2);
    let deadline = bus.pipe(
        &["batch", "--interactive", "--operation-ms", "20"],
        &format!("{}\n{{\"cmd\":\"status\"}}", fail["steps"][1]),
    );
    assert_eq!(deadline[0]["error"], "timeout");
    assert_eq!(deadline.len(), 2);
    assert_eq!(bus.run(&["read", slider])["value"], 2.0);
    let strict = serde_json::json!([{"cmd":"set-value","id":slider,"value":1.25},{"cmd":"set-value","id":slider,"value":8}]);
    assert_eq!(
        bus.run(&["transaction", &strict.to_string()])["error"],
        "condition_failed"
    );
    assert_eq!(bus.run(&["read", slider])["value"], 1.5);
    let steps = serde_json::json!([{"cmd":"find","pid":std::process::id(),"name":"Volume","within":slider,"exact":true,"as":"v"},{"cmd":"values","ids":["$v"],"set":[2]},{"cmd":"expect","checks":[{"id":"$v","value":2}]}]);
    let tx = bus.run(&["transaction", &steps.to_string()]);
    assert_eq!(
        tx,
        serde_json::json!({"executed":3,"result":{"matched":true}})
    );
    let check = bus.run(&["inspect", entry]);
    assert_eq!(
        check["window_rect"],
        serde_json::json!([4, 8, 100, 30]),
        "{check}"
    );
    assert_eq!(check["children"], 0);
    assert_eq!(check["caret"], 0);
    assert_eq!(check["selections"], 0);
    assert!(check["interfaces"].is_array());
    assert!(!check.to_string().contains("こんにちは"));
    assert_eq!(bus.run(&["caret", entry, "2"])["accepted"], true);
    assert_eq!(bus.run(&["caret", entry, "6"])["error"], "invalid_offset");
    assert_eq!(bus.run(&["select-text", entry, "1", "3"])["accepted"], true);
    assert_eq!(bus.run(&["select-text", entry, "2", "5"])["accepted"], true);
    assert_eq!(
        bus.run(&["select-text", entry, "2", "2"])["error"],
        "invalid_offset"
    );
    let changed = bus.run(&["inspect", entry]);
    assert_eq!(changed["caret"], 2);
    assert_eq!(changed["selections"], 1);
    assert_eq!(
        bus.run(&["set-value", slider, "10.5"])["error"],
        "invalid_value"
    );
    assert_eq!(
        bus.run(&["set-value", slider, "4.25"]),
        serde_json::json!({"matched":false,"value":4.5})
    );
    assert_eq!(bus.run(&["read", slider])["value"], 4.5);
    assert_eq!(
        bus.run(&["set-value", entry, "1"])["error"],
        "value_unavailable"
    );
    assert_eq!(
        bus.run(&["select-text", slider, "1", "2"])["error"],
        "not_readable"
    );
    let rows = bus.pipe(
        &["batch"],
        &serde_json::json!({"cmd":"set-value","id":slider,"value":2.0}).to_string(),
    );
    assert_eq!(rows[0]["error"], "read_only");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn search_and_act_across_processes() {
    let bus = Bus::new();
    let (_conn, log) = fixture(&bus).await;
    let pid = std::process::id().to_string();
    assert_eq!(bus.run(&["status"])["atspi_enabled"], true);
    let apps = bus.run(&["apps"]);
    assert_eq!(apps["items"][0]["name"], "Fixture", "{apps}");
    let windows = bus.run(&["windows"]);
    assert_eq!(
        bus.run(&["snapshot"]),
        serde_json::json!({"apps":1,"windows":1,"active_pids":[std::process::id()],"skipped_apps":0})
    );
    assert!(!windows.to_string().contains("Private title"));
    assert_eq!(
        bus.run(&["windows", "--pid", &pid, "--titles"])["items"][0]["name"],
        "Private title"
    );
    let all = bus.run(&["find", &pid]);
    assert_eq!(all["items"].as_array().unwrap().len(), 6, "{all}");
    assert_eq!(bus.run(&["find", &pid, "--all"]), all);
    assert_eq!(
        bus.run(&["find", &pid, "--all", "--limit", "1"])["truncated"],
        true
    );
    assert_eq!(all["skipped"], 1);
    assert_eq!(bus.run(&["find", &pid, "--limit", "1"])["truncated"], true);
    assert_eq!(
        bus.run(&["find", &pid, "--limit", "0"])["error"],
        "invalid_limit"
    );
    assert_eq!(bus.run(&["find", "0"])["error"], "app_not_found");
    let root = windows["items"][0]["id"].as_str().unwrap();
    let found = bus.run(&["find", &pid, "--name", "СОХР", "--within", root]);
    let button = found["items"][0]["id"].as_str().unwrap();
    assert_eq!(found["items"][0]["actions"][0], "press");
    let compact = bus.run(&[
        "find",
        &pid,
        "--name",
        "Сохранить",
        "--exact",
        "--compact",
        "--timeout-ms",
        "1500",
    ]);
    assert_eq!(
        compact["items"][0],
        serde_json::json!({"id":button,"name":"Сохранить","role":"button"})
    );
    assert_eq!(bus.run(&["find", &pid, "--exact"])["error"], "missing_name");
    assert_eq!(
        bus.run(&["find", &pid, "--timeout-ms", "0"])["error"],
        "invalid_timeout"
    );
    assert_eq!(
        bus.run(&[
            "find",
            &pid,
            "--name",
            "Сохр",
            "--exact",
            "--timeout-ms",
            "180"
        ])["error"],
        "condition_timeout"
    );
    let rows=bus.pipe(&["batch"],&serde_json::json!({"cmd":"find","pid":std::process::id(),"role":"entry","compact":true,"bounds":true}).to_string());
    assert_eq!(
        rows[0]["items"][0]["window_rect"],
        serde_json::json!([4, 8, 100, 30])
    );
    let editors = bus.run(&["find", &pid, "--role", "entry", "--state", "focused"]);
    assert_eq!(editors["items"][0]["editable"], true, "{editors}");
    let editor = editors["items"][0]["id"].as_str().unwrap();
    assert_eq!(bus.run(&["act", button, "press"])["accepted"], true);
    assert_eq!(bus.run(&["focus", editor])["accepted"], true);
    assert_eq!(bus.run(&["text", editor, "Привет"])["accepted"], true);
    assert_eq!(
        bus.run(&["act", button, "other"])["error"],
        "unsupported_action"
    );
    assert_eq!(
        bus.run(&["act", button, "open"])["error"],
        "ambiguous_action"
    );
    let lines = format!(
        "{}\n{}",
        serde_json::json!({"cmd":"act","id":button,"action":"reject"}),
        serde_json::json!({"cmd":"focus","id":editor})
    );
    let rows = bus.pipe(&["batch", "--control"], &lines);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["error"], "action_rejected");
    assert_eq!(bus.run(&["focus", button])["error"], "not_focusable");
    assert_eq!(bus.run(&["focus", "1:bad:/path"])["error"], "invalid_id");
    assert_eq!(bus.run(&["text", button, "x"])["error"], "not_editable");
    assert_eq!(bus.run(&["focus", "bad"])["error"], "invalid_id");
    assert_eq!(
        bus.run(&["focus", &button.replace("/button", "/editor")])["error"],
        "stale_id"
    );
    assert_eq!(
        bus.run(&["find", "1", "--within", root])["error"],
        "wrong_app"
    );
    let label = all["items"][4]["id"].as_str().unwrap();
    assert_eq!(bus.run(&["focus", label])["error"], "disabled");
    assert_eq!(bus.run(&["act", label, "press"])["error"], "disabled");
    assert_eq!(*log.0.lock().unwrap(), ["press:0", "focus", "Привет"]);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn wait_for_an_element_without_an_id() {
    let bus = Bus::new();
    let (conn, _) = fixture(&bus).await;
    let server = conn.object_server();
    server.remove::<Widget, _>("/button").await.unwrap();
    let publisher = conn.clone();
    let delayed = tokio::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_millis(160)).await;
        publisher
            .object_server()
            .at("/button", Widget(Role::Button, "Ready", vec![]))
            .await
            .unwrap();
    });
    let found = bus.run(&[
        "find",
        &std::process::id().to_string(),
        "--name",
        "Ready",
        "--timeout-ms",
        "2000",
        "--exact",
    ]);
    delayed.await.unwrap();
    assert_eq!(found["items"][0]["name"], "Ready", "{found}");
}
