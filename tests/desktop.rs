#[path = "desktop/accessibility.rs"]
mod accessibility;
mod common;
#[path = "desktop/display.rs"]
mod display;
#[path = "desktop/eis.rs"]
mod eis;
#[path = "desktop/file_check.rs"]
mod file_check;
#[path = "desktop/input.rs"]
mod input;
#[path = "desktop/named.rs"]
mod named;
#[path = "desktop/native.rs"]
mod native;
#[path = "desktop/services.rs"]
mod services;
#[path = "desktop/stream.rs"]
mod stream;
#[path = "desktop/vision.rs"]
mod vision;
#[path = "desktop/x11.rs"]
mod x11;

use common::{Bus, binary, screen};
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write};
use std::process::Stdio;

#[test]
fn session_commands() {
    let bus = Bus::new();
    for topic in [
        "quick",
        "planning",
        "performance",
        "recipes",
        "no-screen",
        "js",
        "input",
        "windows",
        "accessibility",
        "vision",
        "troubleshooting",
        "graphics",
    ] {
        let out = binary().arg(format!("--skill={topic}")).output().unwrap();
        assert!(out.status.success());
        let guide = String::from_utf8(out.stdout).unwrap();
        let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("skills")
            .join(format!("{topic}.md"));
        assert_eq!(guide, std::fs::read_to_string(source).unwrap());
        for block in guide.split("```jsonl\n").skip(1) {
            let (examples, _) = block.split_once("```").unwrap();
            // The planner validates every step before resolving the first variable.
            // Stop there so even valid input examples never reach a device.
            let mut steps = vec![json!({"cmd":"read","id":"$missing"})];
            for line in examples.lines() {
                let mut cmd: Value = serde_json::from_str(line).unwrap();
                if cmd["cmd"] == "js" {
                    if cmd["write"] == true {
                        assert_eq!(bus.pipe(&["batch"], line)[0]["error"], "read_only");
                    } else if cmd["source"].is_null() {
                        // Each example runs in a fresh process. A reuse must refer to an earlier definition.
                        assert!(
                            examples
                                .lines()
                                .take_while(|item| *item != line)
                                .any(|item| {
                                    let definition: Value = serde_json::from_str(item).unwrap();
                                    definition["source"].is_string()
                                        && definition["name"] == cmd["name"]
                                        && definition["pid"] == cmd["pid"]
                                })
                        );
                        assert_eq!(bus.pipe(&["batch"], line)[0]["error"], "js_name_unknown");
                    } else {
                        assert_eq!(bus.pipe(&["batch"], line)[0]["error"], "lock_state_unknown");
                    }
                    continue;
                }
                if cmd["cmd"] == "script" || cmd["cmd"] == "transaction" {
                    steps.append(cmd["steps"].as_array_mut().unwrap());
                } else {
                    steps.push(cmd);
                }
            }
            if steps.len() == 1 {
                continue;
            }
            let result = bus.run(&["script", &json!(steps).to_string()]);
            assert_eq!(result["error"], "unknown_variable", "{topic}: {result}");
        }
    }
    for (steps, error) in [
        ("[]", "invalid_script"),
        (r#"[{"cmd":"script","steps":[]}]"#, "invalid_script"),
        (r#"[{"cmd":"read","id":"$missing"}]"#, "unknown_variable"),
        (
            r#"[{"cmd":"status","as":"s"},{"cmd":"read","id":"$s"}]"#,
            "missing_target",
        ),
    ] {
        assert_eq!(bus.run(&["script", steps])["error"], error);
    }
    assert_eq!(
        bus.pipe(&["batch"], r#"{"cmd":"script","steps":[{"cmd":"status"}]}"#)[0]["error"],
        "read_only"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn app_catalog() {
    let bus = Bus::new();
    let conn = bus.connect().await;
    screen(&conn, false).await;
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::Builder::new()
        .permissions(std::fs::Permissions::from_mode(0o700))
        .tempdir()
        .unwrap();
    let _socket = std::os::unix::net::UnixListener::bind(dir.path().join("wayland-7")).unwrap();
    let auth = tempfile::NamedTempFile::new_in(dir.path()).unwrap();
    struct SessionEnvironment(Vec<String>);
    #[zbus::interface(name = "org.freedesktop.systemd1.Manager")]
    impl SessionEnvironment {
        #[zbus(property)]
        fn environment(&self) -> Vec<String> {
            self.0.clone()
        }
    }
    conn.request_name("org.freedesktop.systemd1").await.unwrap();
    conn.object_server()
        .at(
            "/org/freedesktop/systemd1",
            SessionEnvironment(vec![
                "DISPLAY=:83".into(),
                "WAYLAND_DISPLAY=wayland-7".into(),
                format!("XDG_RUNTIME_DIR={}", dir.path().display()),
                format!("XAUTHORITY={}", auth.path().display()),
            ]),
        )
        .await
        .unwrap();
    let root = dir.path().join("applications");
    std::fs::create_dir(&root).unwrap();
    for (file, hidden) in [("sample", false), ("hidden", true)] {
        std::fs::write(root.join(format!("{file}.desktop")),format!("[Desktop Entry]\nType=Application\nName=Sample App\nHidden={hidden}\nExec=/bin/true\n")).unwrap();
    }
    let run = |args: &[&str]| {
        let r = binary()
            .env("DBUS_SESSION_BUS_ADDRESS", &bus.address)
            .env("XDG_DATA_HOME", dir.path())
            .env("XDG_RUNTIME_DIR", dir.path())
            .env("WAYLAND_DISPLAY", "wayland-7")
            .env_remove("SSH_CONNECTION")
            .env_remove("SSH_TTY")
            .env_remove("YDODESK_NO_DISCOVERY")
            .env("XDG_DATA_DIRS", dir.path())
            .env_remove("DISPLAY")
            .env_remove("XAUTHORITY")
            .args(args)
            .output()
            .unwrap();
        serde_json::from_slice::<Value>(&r.stdout).unwrap()
    };
    assert_eq!(run(&["app", "list"])["items"].as_array().unwrap().len(), 1);
    assert_eq!(run(&["app", "wait"])["error"], "invalid_target");
    std::fs::write(root.join("invalid.desktop"), [255]).unwrap();
    std::fs::write(
        root.join("broken.desktop"),
        "[Desktop Entry]\nType=Application\nName=Broken\nExec=/nonexistent/ydodesk-test-missing\n",
    )
    .unwrap();
    assert_eq!(
        run(&["app", "search", "sample"])["items"][0]["id"],
        "sample"
    );
    assert_eq!(run(&["app", "launch", "hidden"])["error"], "app_not_found");
    if std::process::Command::new("gio")
        .arg("version")
        .output()
        .is_ok()
    {
        assert_eq!(run(&["app", "launch", "broken"])["error"], "launch_failed");
        assert_eq!(run(&["app", "launch", "sample.desktop"])["requested"], true);
    }
}

#[test]
fn cli_offline_and_skill() {
    let schema = binary().args(["schema", "values"]).output().unwrap();
    let data: Value = serde_json::from_slice(&schema.stdout).unwrap();
    assert_eq!(data["required"], json!(["ids"]));
    assert_eq!(data["optional"], json!(["set"]));
    let output = binary().arg("--skill").output().unwrap();
    assert!(output.status.success());
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        include_str!("../prompts/SKILL.md")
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

#[test]
fn field_suggestions() {
    let rows = Bus::new().pipe(
        &["batch", "--interactive", "--control"],
        r#"{"cmd":"key","key":"private"}
{"cmd":"type","text":"private"}
{"cmd":"schema","command":"private"}
{"cmd":"ui","limti":10}
{"cmd":"script","steps":[{"cmd":"key","key":"private"}]}
{"cmd":"ui","private":"private"}
{"cmd":"key","private":1,"other":2}
{"cmd":"key","chord":"a","key":"private"}
{"cmd":"window-geometry","id":"@w1","z":3}
{"cmd":"key","abcdefghijklmnopqrstuvwxyzabcdefghijklmnopqrstuvwxyzabcdefghijklmnop":"private"}
{"cmd":"schema","operation":"key"}"#,
    );
    let (last, errors) = rows.split_last().unwrap();
    assert_eq!(last["cmd"], "key");
    assert_eq!(errors.len(), 10);
    for (i, row) in errors.iter().enumerate() {
        assert_eq!(row["reason"], "unknown_field", "{row}");
        assert!(!row.to_string().contains("private"));
        let expected = ["chord", "value", "operation", "limit", "chord"];
        assert_eq!(row["suggestion"], json!(expected.get(i)), "{row}");
    }
    assert_eq!(rows[4]["step"], 1);
    assert_eq!(rows[4]["line"], 5);
    let direct = Bus::new().run(&[
        "transaction",
        r#"[{"cmd":"status"},{"cmd":"key","key":"private"}]"#,
    ]);
    assert_eq!(direct["suggestion"], "chord", "{direct}");
    assert_eq!(direct["step"], 2);
    assert_eq!(direct["executed"], 0);
}

#[test]
fn session_metrics_and_recoverable_steps() {
    let mut child = binary()
        .args([
            "batch",
            "--control",
            "--compact",
            "--stats",
            "--interactive",
            "--operation-ms",
            "500",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let data = r#"{"cmd":"script","steps":[{"cmd":"status"},{"cmd":"read","id":"$missing"}]}
{"cmd":"script","steps":[{"cmd":"find"}]}
{"cmd":"status"}
{"cmd":"apps"}"#;
    child
        .stdin
        .take()
        .unwrap()
        .write_all(data.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    let parse = |bytes: Vec<u8>| {
        String::from_utf8(bytes)
            .unwrap()
            .lines()
            .map(|l| serde_json::from_str::<Value>(l).unwrap())
            .collect::<Vec<_>>()
    };
    let rows = parse(out.stdout);
    assert_eq!(
        rows[0],
        json!({"error":"unknown_variable","step":2,"executed":1,"line":1,"continuing":true})
    );
    assert_eq!(rows[1]["missing_field"], "pid");
    assert_eq!(rows[2]["session_bus"], false);
    assert_eq!(rows[3]["error"], "atspi_unavailable");
    let stats = parse(out.stderr);
    assert_eq!(stats.len(), 4);
    assert_eq!(stats[3]["calls"], 4);
    assert_eq!(stats[3]["errors"], 3);
    assert_eq!(stats[3]["operations"], 3);
    assert_eq!(stats[0]["delta"]["cmd"], "script");
    assert_eq!(stats[0]["delta"]["operations"], 1);
    assert_eq!(stats[1]["delta"]["operations"], 0);
    assert_eq!(stats[2]["delta"]["cmd"], "status");
    for field in [
        "operations",
        "errors",
        "estimated_tokens",
        "estimated_input_tokens",
        "estimated_output_tokens",
    ] {
        let sum: u64 = stats
            .iter()
            .map(|r| r["delta"][field].as_u64().unwrap())
            .sum();
        assert_eq!(stats[3][field], sum);
    }
    assert_eq!(stats[0]["input_bytes"], data.lines().next().unwrap().len());
    assert!(stats[3]["estimated_tokens"].as_u64().unwrap() > 0);
    assert_eq!(stats[3]["ui_queries"], 0);
    assert!(stats[3]["estimated_input_tokens"].as_u64().unwrap() > 0);
    assert!(stats[3]["estimated_output_tokens"].as_u64().unwrap() > 0);
    assert!(stats[3]["total_elapsed_us"].as_u64().unwrap() > 0);
    assert!(!format!("{stats:?}").contains("missing"));
    let out = binary().args(["status", "--stats"]).output().unwrap();
    assert_eq!(parse(out.stderr)[0]["calls"], 1);
    assert!(
        !binary()
            .args(["status", "--operation-ms", "0"])
            .output()
            .unwrap()
            .status
            .success()
    );
}

#[test]
fn stats_report_groups_without_logging_untrusted_command_names() {
    let mut child = binary()
        .args(["batch", "--interactive", "--control", "--stats"])
        .stdin(Stdio::piped())
        .stderr(Stdio::piped())
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    let requests = r#"{"cmd":"secret"}
{"cmd":"transaction","steps":[{"cmd":"status"},{"cmd":"status"}]}
{"cmd":"js","source":"secret"}"#;
    child
        .stdin
        .take()
        .unwrap()
        .write_all(requests.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    let text = String::from_utf8(out.stderr).unwrap();
    assert!(!text.contains("secret"));
    let rows: Vec<Value> = text
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(rows[0]["delta"]["cmd"], "invalid");
    assert_eq!(rows[1]["delta"]["cmd"], "transaction");
    assert_eq!(rows[1]["delta"]["operations"], 2);
    assert_eq!(rows[2]["delta"]["cmd"], "js");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn locks_and_fail_fast() {
    let bus = Bus::new();
    let failed = bus.pipe(
        &["batch", "--interactive"],
        "bad json\n{\"cmd\":\"click\",\"button\":\"left\"}\n{\"cmd\":\"apps\"}",
    );
    assert_eq!(failed.len(), 2);
    assert_eq!(failed[0]["continuing"], true);
    assert_eq!(failed[1]["error"], "read_only");
    let rows = bus.pipe(
        &["batch"],
        "{\"cmd\":\"status\"}\n{\"cmd\":\"click\",\"button\":\"left\"}\n{\"cmd\":\"apps\"}\n",
    );
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[1]["error"], "read_only");
    let bad = bus.pipe(&["batch"], "{\"cmd\":\"status\"}\n{\"cmd\":\"act\"}");
    assert_eq!(bad[1]["line"], 2);
    assert_eq!(bad[1]["missing_field"], "id");
    let script = bus.pipe(
        &["batch", "--control"],
        r#"{"cmd":"script","steps":[{"cmd":"status","as":"s"},{"cmd":"find"}]}"#,
    );
    assert_eq!(script[0]["step"], 2);
    assert_eq!(script[0]["missing_field"], "pid");
    let secret = bus.pipe(&["batch"], r#"{"cmd":"find","pid":"private"}"#);
    assert!(!secret[0].to_string().contains("private"));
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
        .arg("--stats")
        .stderr(Stdio::null())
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
    assert!(list["result"]["tools"][0]["inputSchema"]["properties"]["compact"].is_object());
    let command = &list["result"]["tools"][0]["inputSchema"]["properties"]["command"];
    let names = command["properties"]["cmd"]["enum"].as_array().unwrap();
    assert!(names.contains(&json!("ui")) && names.contains(&json!("schema")));
    assert!(!names.contains(&json!("serve")));
    assert!(list.to_string().len() < 3500);
    writeln!(
        stdin,
        "{}",
        json!({"jsonrpc":"2.0","id":92,"method":"tools/call","params":{
            "name":"desktop","arguments":{"command":{"cmd":"schema","operation":"ui","full":true}}}})
    )
    .unwrap();
    let full = next();
    let spec = &full["result"]["structuredContent"];
    assert_eq!(spec["properties"]["cmd"]["const"], "ui");
    assert_eq!(spec["additionalProperties"], false);
    assert!(spec["properties"]["fields"].is_object());
    writeln!(
        stdin,
        "{}",
        json!({"jsonrpc":"2.0","id":91,"method":"tools/call","params":{
            "name":"desktop","arguments":{"command":{"cmd":"key","key":"private"}}}})
    )
    .unwrap();
    let reply = next().to_string();
    assert!(reply.contains("suggestion") && reply.contains("chord") && !reply.contains("private"));
    writeln!(stdin,"{}",json!({"jsonrpc":"2.0","id":90,"method":"tools/call","params":{"name":"desktop","arguments":{"command":{"cmd":"schema","operation":"values"}}}})).unwrap();
    assert_eq!(
        next()["result"]["structuredContent"]["required"],
        json!(["ids"])
    );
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
        json!({"cmd":"target","pid":77}),
        json!({"cmd":"refocus"}),
        json!({"cmd":"transaction","steps":[{"cmd":"key","chord":"b"}]}),
        json!({"cmd":"script","steps":[{"cmd":"key","chord":"b"}]}),
        json!({"cmd":"mouse","kind":"ellipse","center":"10,10","radius":"2"}),
        json!({"cmd":"app","operation":"launch","query":"example"}),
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
        for (n, command) in [
            (12, json!({"cmd":"ui","pid":pid,"all":true})),
            (13, json!({"cmd":"inspect","id":"@4"})),
        ] {
            writeln!(stdin,"{}",json!({"jsonrpc":"2.0","id":n,"method":"tools/call","params":{"name":"desktop","arguments":{"command":command}}})).unwrap();
            let result = next();
            assert_ne!(result["result"]["isError"], true, "{result}");
        }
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
        for (command, key) in [
            (
                json!({"cmd":"expect","checks":[{"id":id,"value":2.5}]}),
                "matched",
            ),
            (
                json!({"cmd":"ui","pid":pid,"interactive_only":true,"all":true,"fields":["name","role"]}),
                "columns",
            ),
            (json!({"cmd":"snapshot-diff"}), "changed"),
        ] {
            writeln!(
                stdin,
                "{}",
                json!({"jsonrpc":"2.0","id":19,"method":"tools/call",
                "params":{"name":"desktop","arguments":{"command":command,"compact":true}}})
            )
            .unwrap();
            let response = next();
            assert!(
                response["result"]["structuredContent"].get(key).is_some(),
                "{response}"
            );
        }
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
