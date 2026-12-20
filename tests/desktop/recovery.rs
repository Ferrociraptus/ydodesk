use super::*;
use serde_json::json;

#[test]
fn desktop_regression_discovery_and_typing() {
    let bus = Bus::new();
    let app = bus.run(&["schema", "app"]);
    assert_eq!(app["launch"]["bind"], "APP_ID");
    assert_eq!(app["launch"]["operation"], "launch");
    assert_eq!(bus.run(&["schema", "window"])["example"]["action"], "focus");
    let rows = bus.pipe(
        &["batch", "--interactive", "--control"],
        r#"{"cmd":"window-search","fields":["title"]}
{"cmd":"key","chord":"ctrl++"}
{"cmd":"app","operation":"launch","query":"private","bind":true}
{"cmd":"schema","operation":"missing"}
{"cmd":"schema","operation":"key"}"#,
    );
    assert_eq!(rows[0]["error"], "title_requires_titles");
    assert_eq!(rows[0]["hint"], "set_titles_true_or_omit_title");
    assert_eq!(rows[1]["hint"], "use_key_names_or_type_text");
    assert_eq!(rows[2]["field"], "bind");
    assert_eq!(rows[2]["hint"], "bind_requires_exact_app_id");
    assert_eq!(rows[3]["hint"], "use_schema_with_command_name");
    assert_eq!(rows[4]["cmd"], "key");
    assert!(!format!("{rows:?}").contains("private"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn desktop_regression_fill_text_alias_and_duplicate_rejection() {
    let bus = Bus::new();
    let (conn, _) = fixture(&bus).await;
    let server = conn.object_server();
    server.remove::<Editor, _>("/editor").await.unwrap();
    let data = Arc::new(Mutex::new(String::new()));
    server
        .at("/editor", UpdatingEditor(data.clone()))
        .await
        .unwrap();
    server
        .at("/editor", TextField(data, 0, None))
        .await
        .unwrap();
    let pid = std::process::id();
    let id = &bus.run(&["find", &pid.to_string(), "--role", "entry"])["items"][0]["id"];
    let lines = [
        json!({"cmd":"fill","id":id,"text":"Тест 7429"}),
        json!({"cmd":"fill","id":id,"value":"first","text":"second"}),
        json!({"cmd":"read","id":id}),
    ]
    .map(|q| q.to_string())
    .join("\n");
    let rows = bus.pipe(&["batch", "--control", "--interactive"], &lines);
    assert!(rows[0].get("error").is_none(), "{rows:?}");
    assert_eq!(rows[1]["error"], "invalid_command");
    assert_eq!(rows[2]["text"], "Тест 7429");
}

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
