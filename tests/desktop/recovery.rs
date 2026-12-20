use super::*;
use serde_json::json;

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn stale_and_unreadable_script_targets_keep_the_interactive_session() {
    let bus = Bus::new();
    let (_conn, _) = fixture(&bus).await;
    let pid = std::process::id();
    let find = |role: &str| {
        bus.run(&["find", &pid.to_string(), "--role", role])["items"][0]["id"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    let stale = find("entry").replace("/editor", "/label");
    let button = find("button");
    let lines = [
        json!({"cmd":"ui","pid":pid,"all":true,"fields":["name"]}),
        json!({"cmd":"js","write":true,"pid":pid,"source":format!("desktop.element('{button}').read()")}),
        json!({"cmd":"js","write":true,"pid":pid,"source":format!("desktop.element('{stale}').read()")}),
        json!({"cmd":"js","pid":pid,"source":"throw 1"}),
        json!({"cmd":"snapshot-diff"}),
    ].map(|q|q.to_string()).join("\n");
    let replies = bus.pipe(&["batch", "--control", "--interactive"], &lines);
    assert_eq!(replies.len(), 5, "{replies:?}");
    assert_eq!(replies[1]["error"], "not_readable");
    assert_eq!(replies[1]["hint"], "inspect_interfaces");
    assert_eq!(replies[2]["error"], "stale_id");
    assert_eq!(replies[2]["hint"], "refresh_ui");
    for reply in &replies[1..3] {
        assert_eq!(reply["retry_safe"], false);
        assert_eq!(reply["continuing"], true);
    }
    assert_eq!(replies[3]["error"], "js_exception");
    assert_eq!(replies[4]["changed"], json!([]));
    let plain = bus.pipe(&["batch", "--control"], &lines);
    assert_eq!(plain.len(), 2);
    assert_eq!(plain[1]["error"], "not_readable");
}
