use super::*;
use serde_json::json;

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn dialog_checks_scope_and_closure() {
    let bus = Bus::new();
    let (conn, log) = fixture(&bus).await;
    let s = conn.object_server();
    s.remove::<Widget, _>("/button").await.unwrap();
    s.at("/button", Widget(Role::Button, "Confirm", vec![]))
        .await
        .unwrap();
    let pid = std::process::id().to_string();
    let find = |name: &str| {
        bus.run(&["find", &pid, "--name", name])["items"][0]["id"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    let id = find("Confirm");
    let field = find("Message");
    let accept = json!({"cmd":"dialog","action":"accept","id":id});
    assert_eq!(
        bus.pipe(&["batch"], &accept.to_string())[0]["error"],
        "read_only"
    );
    assert_eq!(
        bus.run(&["dialog", "cancel", &id])["error"],
        "dialog_not_found"
    );
    assert_eq!(
        bus.run(&["dialog", "accept", &id, "--timeout-ms", "0"])["error"],
        "invalid_timeout"
    );
    s.remove::<Widget, _>("/window").await.unwrap();
    s.at(
        "/window",
        Widget(Role::Dialog, "Prompt", vec!["/button", "/editor"]),
    )
    .await
    .unwrap();
    assert_eq!(
        bus.run(&["dialog", "accept", &field])["error"],
        "invalid_target"
    );
    let own = json!([{"id":id,"state":"enabled"}]);
    assert_eq!(
        bus.run(&["dialog", "accept", &id, "--checks", &own.to_string()])["error"],
        "invalid_target"
    );
    assert!(log.0.lock().unwrap().is_empty());
    let cancel = json!({"cmd":"dialog","action":"cancel","id":id,"timeout_ms":100});
    let results = bus.pipe(
        &["batch", "--interactive", "--control"],
        &format!("{cancel}\n{accept}\n{}", json!({"cmd":"status"})),
    );
    assert_eq!(results[0]["error"], "outcome_unknown", "{results:?}");
    assert_eq!(results[1]["error"], "recovery_required");
    assert_eq!(log.0.lock().unwrap().len(), 1);

    let action = log.clone();
    let session = conn.clone();
    let close = tokio::spawn(async move {
        while action.0.lock().unwrap().len() < 2 {
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
        let s = session.object_server();
        s.remove::<Widget, _>("/window").await.unwrap();
        s.at("/window", Widget(Role::Window, "Parent", vec!["/editor"]))
            .await
            .unwrap();
    });
    let checks = json!([{"id":field,"state":"focused"}]);
    let result = bus.run(&["dialog", "accept", &id, "--checks", &checks.to_string()]);
    assert_eq!(result["closed"], true, "{result}");
    assert_eq!(result["effect_verified"], true);
    assert_eq!(result["action"], "accept");
    close.await.unwrap();
}
