#[path = "desktop/accessibility.rs"]
mod accessibility;
mod common;
#[path = "desktop/display.rs"]
mod display;
#[path = "desktop/input.rs"]
mod input;
#[path = "desktop/native.rs"]
mod native;
#[path = "desktop/services.rs"]
mod services;
#[path = "desktop/vision.rs"]
mod vision;

use common::{Bus, binary, screen};
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write};
use std::process::Stdio;

#[test]
fn cli_offline_and_skill() {
    let output = binary().arg("--skill").output().unwrap();
    assert!(output.status.success());
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        include_str!("../SKILL.md")
    );
    for (command, expected) in [
        ("status", json!({"session_bus":false})),
        ("capabilities", json!({"session_bus":false})),
        ("players", json!({"error":"no_session_bus"})),
        ("apps", json!({"error":"atspi_unavailable"})),
        ("outputs", json!({"error":"wayland_unavailable"})),
    ] {
        let out = binary().arg(command).output().unwrap();
        assert_eq!(
            serde_json::from_slice::<Value>(&out.stdout).unwrap(),
            expected
        );
    }
    assert!(
        !binary()
            .arg("unsupported")
            .output()
            .unwrap()
            .status
            .success()
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn locks_and_fail_fast() {
    let bus = Bus::new();
    let rows = bus.pipe(
        &["batch"],
        "{\"cmd\":\"status\"}\n{\"cmd\":\"click\",\"button\":\"left\"}\n{\"cmd\":\"apps\"}\n",
    );
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[1]["error"], "read_only");
    for invalid in [
        r#"{"cmd":"serve"}"#,
        r#"{"cmd":"status","extra":1}"#,
        "not json",
    ] {
        assert_eq!(bus.pipe(&["batch"], invalid)[0]["error"], "invalid_command");
    }
    assert_eq!(
        bus.run(&["focus", "invalid"])["error"],
        "lock_state_unknown"
    );
    let conn = bus.connect().await;
    screen(&conn, true).await;
    assert_eq!(bus.run(&["click", "left"])["error"], "locked");
    assert_eq!(bus.run(&["read", "id"])["error"], "locked");
    assert_eq!(bus.run(&["find", "123", "--bounds"])["error"], "locked");
    assert_eq!(bus.run(&["wait", "id", "--text", "5"])["error"], "locked");
}

#[test]
fn mcp_stdio_read_only() {
    check_mcp(None);
}

fn check_mcp(target: Option<(&Bus, &str)>) {
    let mut cmd = binary();
    if let Some((bus, _)) = target {
        cmd.env("DBUS_SESSION_BUS_ADDRESS", &bus.address);
    }
    let mut child = cmd
        .arg("serve")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
    let mut next = || -> Value { serde_json::from_str(&lines.next().unwrap().unwrap()).unwrap() };
    writeln!(stdin,"{}",json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{
        "protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"test","version":"1"}}})).unwrap();
    let hello = next();
    assert_eq!(hello["result"]["serverInfo"]["name"], "ydodesk", "{hello}");
    writeln!(
        stdin,
        "{}",
        json!({"jsonrpc":"2.0","method":"notifications/initialized"})
    )
    .unwrap();
    writeln!(
        stdin,
        "{}",
        json!({"jsonrpc":"2.0","id":2,"method":"tools/list","params":{}})
    )
    .unwrap();
    let list = next();
    assert_eq!(list["result"]["tools"][0]["name"], "desktop");
    assert!(list["result"]["tools"][0]["inputSchema"]["properties"]["command"].is_object());
    for (id, command) in [
        (3, json!({"cmd":"status"})),
        (4, json!({"cmd":"key","chord":"a"})),
    ] {
        writeln!(
            stdin,
            "{}",
            json!({"jsonrpc":"2.0","id":id,"method":"tools/call",
            "params":{"name":"desktop","arguments":{"command":command}}})
        )
        .unwrap();
    }
    let mut responses = [next(), next()];
    responses.sort_by_key(|r| r["id"].as_i64());
    assert_eq!(
        responses[0]["result"]["structuredContent"]["session_bus"],
        target.is_some()
    );
    assert_eq!(responses[1]["result"]["isError"], true);
    assert_eq!(
        responses[1]["result"]["structuredContent"]["error"],
        "read_only"
    );
    writeln!(
        stdin,
        "{}",
        json!({"jsonrpc":"2.0","id":7,"method":"tools/call",
        "params":{"name":"desktop","arguments":{"command":{"cmd":"window","id":"fake","action":"close"}}}})
    ).unwrap();
    assert_eq!(next()["result"]["structuredContent"]["error"], "read_only");
    for command in [
        json!({"cmd":"input-session","devices":"both"}),
        json!({"cmd":"screenshot"}),
        json!({"cmd":"locate","template":"icon.png","screen":true}),
        json!({"cmd":"gesture","sequence":[{"key":"c"}]}),
        json!({"cmd":"drag","dx":5,"dy":2}),
        json!({"cmd":"window-state","id":"fake","add":["above"]}),
    ] {
        writeln!(
            stdin,
            "{}",
            json!({"jsonrpc":"2.0","id":8,"method":"tools/call",
            "params":{"name":"desktop","arguments":{"command":command}}})
        )
        .unwrap();
        let value = next();
        assert_eq!(
            value["result"]["structuredContent"]["error"], "read_only",
            "{value}"
        );
    }
    assert!(!list.to_string().contains("kde-compat"));
    if let Some((_, id)) = target {
        let pid = id.split(':').next().unwrap().parse::<u32>().unwrap();
        writeln!(stdin,"{}",json!({"jsonrpc":"2.0","id":9,"method":"tools/call",
          "params":{"name":"desktop","arguments":{"command":{"cmd":"find","pid":pid,"name":"Message","exact":true,"bounds":true,"compact":true,"timeout_ms":1500}}}})).unwrap();
        assert_eq!(
            next()["result"]["structuredContent"]["items"][0]["window_rect"],
            json!([4, 8, 100, 30])
        );
        writeln!(
            stdin,
            "{}",
            json!({"jsonrpc":"2.0","id":5,"method":"tools/call",
            "params":{"name":"desktop","arguments":{"command":{"cmd":"read","id":id}}}})
        )
        .unwrap();
        assert_eq!(next()["result"]["structuredContent"]["value"], 2.5);
        writeln!(
            stdin,
            "{}",
            json!({"jsonrpc":"2.0","id":6,"method":"tools/call",
            "params":{"name":"desktop","arguments":{"command":{"cmd":"wait","id":id,"value":2.5}}}})
        )
        .unwrap();
        assert_eq!(
            next()["result"]["structuredContent"],
            json!({"matched":true})
        );
    }
    drop(stdin);
    assert!(child.wait().unwrap().success());
}
