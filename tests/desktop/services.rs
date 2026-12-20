use super::{Bus, json};
use crate::common::Lock;
use std::sync::{Arc, Mutex};

struct Manager;

#[zbus::interface(name = "org.kde.KWin.VirtualDesktopManager")]
impl Manager {
    #[zbus(property, name = "count")]
    fn count(&self) -> u32 {
        4
    }
}

struct Workspace(i32);
#[zbus::interface(name = "org.kde.KWin")]
impl Workspace {
    #[zbus(name = "currentDesktop")]
    fn current(&self) -> i32 {
        self.0
    }
    #[zbus(name = "setCurrentDesktop")]
    fn switch(&mut self, n: i32) -> bool {
        if n == 4 {
            return false;
        }
        if n != 3 {
            self.0 = n;
        }
        true
    }
}

struct Player(Arc<Mutex<Vec<&'static str>>>, bool, bool);
#[zbus::interface(name = "org.mpris.MediaPlayer2.Player")]
impl Player {
    #[zbus(property)]
    fn playback_status(&self) -> &str {
        "Paused"
    }
    #[zbus(property)]
    fn can_control(&self) -> bool {
        self.1
    }
    #[zbus(property)]
    fn can_play(&self) -> bool {
        true
    }
    #[zbus(property)]
    fn can_pause(&self) -> bool {
        true
    }
    #[zbus(property)]
    fn can_go_next(&self) -> bool {
        self.2
    }
    #[zbus(property)]
    fn can_go_previous(&self) -> bool {
        self.2
    }
    fn play(&self) {
        self.0.lock().unwrap().push("play");
    }
    fn pause(&self) {
        self.0.lock().unwrap().push("pause");
    }
    fn play_pause(&self) {
        self.0.lock().unwrap().push("play-pause");
    }
    fn stop(&self) {
        self.0.lock().unwrap().push("stop");
    }
    fn next(&self) {
        self.0.lock().unwrap().push("next");
    }
    fn previous(&self) {
        self.0.lock().unwrap().push("previous");
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn workspace_support_is_optional() {
    let bus = Bus::new();
    let conn = bus.connect().await;
    assert_eq!(bus.run(&["capabilities"])["kwin"], false);
    assert_eq!(bus.run(&["workspaces"])["error"], "workspaces_unavailable");
    assert_eq!(bus.run(&["players"])["items"], json!([]));
    conn.request_name("org.freedesktop.ScreenSaver")
        .await
        .unwrap();
    conn.object_server()
        .at("/org/freedesktop/ScreenSaver", Lock(false))
        .await
        .unwrap();
    conn.request_name("org.kde.KWin").await.unwrap();
    assert_eq!(bus.run(&["workspaces"])["error"], "workspaces_unavailable");
    conn.object_server()
        .at("/VirtualDesktopManager", Manager)
        .await
        .unwrap();
    assert_eq!(bus.run(&["workspaces"])["error"], "workspaces_unavailable");
    assert_eq!(bus.run(&["workspace", "2"])["error"], "outcome_unknown");
    conn.object_server()
        .at("/KWin", Workspace(1))
        .await
        .unwrap();
    assert_eq!(bus.run(&["capabilities"])["kwin"], true);
    assert_eq!(
        bus.run(&["workspaces"]),
        json!({"current":1,"count":4,"backend":"kwin"})
    );
    assert_eq!(bus.run(&["workspace", "2"])["current"], 2);
    assert_eq!(bus.run(&["workspace", "0"])["error"], "invalid_workspace");
    assert_eq!(bus.run(&["workspace", "3"])["error"], "outcome_unknown");
    assert_eq!(bus.run(&["workspace", "4"])["error"], "action_rejected");
    assert_eq!(
        bus.pipe(&["batch"], r#"{"cmd":"workspace","number":1}"#)[0]["error"],
        "read_only"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn control_only_a_named_player_on_a_non_kde_bus() {
    let bus = Bus::new();
    let conn = bus.connect().await;
    conn.request_name("org.gnome.ScreenSaver").await.unwrap();
    conn.object_server()
        .at("/org/gnome/ScreenSaver", Gnome)
        .await
        .unwrap();
    let log = Arc::new(Mutex::new(Vec::new()));
    let path = "/org/mpris/MediaPlayer2";
    conn.request_name("org.mpris.MediaPlayer2.fixture")
        .await
        .unwrap();
    conn.object_server()
        .at(path, Player(log.clone(), true, true))
        .await
        .unwrap();
    assert_eq!(bus.run(&["capabilities"])["players"], 1);
    assert_eq!(
        bus.run(&["wait-player", "fixture", "paused"])["status"],
        "Paused"
    );
    assert_eq!(
        bus.run(&["wait-player", "missing", "playing"])["error"],
        "player_not_found"
    );
    assert_eq!(
        bus.run(&["wait-player", "fixture", "stopped", "--timeout-ms", "0"])["error"],
        "invalid_timeout"
    );
    assert_eq!(
        bus.pipe(
            &["batch"],
            r#"{"cmd":"wait-player","player":"fixture","status":"playing","timeout_ms":100}"#
        )[0]["error"],
        "condition_timeout"
    );
    assert_eq!(
        bus.run(&["players"])["items"][0],
        json!({"player":"fixture","status":"Paused"})
    );
    assert_eq!(
        bus.run(&["media", "missing", "play"])["error"],
        "player_not_found"
    );
    let actions = ["play", "pause", "play-pause", "stop", "next", "previous"];
    for action in actions {
        assert_eq!(bus.run(&["media", "fixture", action])["sent"], true);
    }
    conn.object_server()
        .remove::<Player, _>(path)
        .await
        .unwrap();
    assert_eq!(
        bus.run(&["media", "fixture", "play"])["error"],
        "player_unavailable"
    );
    assert!(bus.run(&["players"])["items"][0]["status"].is_null());
    conn.object_server()
        .at(path, Player(log.clone(), false, true))
        .await
        .unwrap();
    assert_eq!(
        bus.run(&["media", "fixture", "play"])["error"],
        "unsupported_action"
    );
    assert_eq!(*log.lock().unwrap(), actions);
    assert_eq!(
        bus.run(&["players", "--actions"])["items"][0]["actions"],
        json!([])
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn discover_and_address_independent_mpris_instances() {
    let bus = Bus::new();
    let first = bus.connect().await;
    let second = bus.connect().await;
    super::screen(&first, false).await;
    let a = Arc::new(Mutex::new(Vec::new()));
    let b = Arc::new(Mutex::new(Vec::new()));
    for (conn, id, log, skip) in [
        (&first, "custom-name", &a, true),
        (&second, "custom-name.instance42", &b, false),
    ] {
        conn.request_name(format!("org.mpris.MediaPlayer2.{id}"))
            .await
            .unwrap();
        conn.object_server()
            .at("/org/mpris/MediaPlayer2", Player(log.clone(), true, skip))
            .await
            .unwrap();
    }
    first.request_name("org.example.OtherPlayer").await.unwrap();
    let items = &bus.pipe(&["batch"], r#"{"cmd":"players","actions":true}"#)[0]["items"];
    assert_eq!(items.as_array().unwrap().len(), 2);
    assert_eq!(items[0]["player"], "custom-name");
    assert_eq!(items[0]["actions"].as_array().unwrap().len(), 6);
    let id = "custom-name.instance42";
    assert_eq!(items[1]["player"], id);
    assert_eq!(
        items[1]["actions"],
        json!(["play", "pause", "play-pause", "stop"])
    );
    assert_eq!(
        bus.run(&["media", id, "next"])["error"],
        "unsupported_action"
    );
    assert_eq!(bus.run(&["media", id, "pause"])["sent"], true);
    assert!(a.lock().unwrap().is_empty());
    assert_eq!(*b.lock().unwrap(), ["pause"]);
    second
        .release_name("org.mpris.MediaPlayer2.custom-name.instance42")
        .await
        .unwrap();
    assert_eq!(bus.run(&["media", id, "play"])["error"], "player_not_found");
    assert!(a.lock().unwrap().is_empty());
}

struct Gnome;
#[zbus::interface(name = "org.gnome.ScreenSaver")]
impl Gnome {
    fn get_active(&self) -> bool {
        false
    }
}
