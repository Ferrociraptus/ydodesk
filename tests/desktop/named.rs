use super::*;

#[test]
fn named_js_is_bounded_and_scoped() {
    let mut child = binary()
        .args(["batch", "--interactive", "--control", "--stats"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let initial = json!({"cmd":"js","name":"read","source":"args.value","pid":12,
        "args":{"value":"');throw 1;//"}});
    let reuse = json!({"cmd":"js","name":"read","pid":12,"args":{"value":42}});
    for request in [
        initial.clone(),
        reuse.clone(),
        initial,
        json!({"cmd":"js","name":"read","pid":13}),
        json!({"cmd":"js","name":"read","pid":12,"write":true}),
        json!({"cmd":"js","name":"read"}),
        json!({"cmd":"js","name":"read","pid":12,"args":{"value":"x".repeat(8192)}}),
        json!({"cmd":"js","name":"bad name","pid":12}),
        reuse,
    ] {
        writeln!(stdin, "{request}").unwrap();
    }
    drop(stdin);
    let output = child.wait_with_output().unwrap();
    let decode = |bytes: &[u8]| {
        String::from_utf8_lossy(bytes)
            .lines()
            .map(|s| serde_json::from_str::<Value>(s).unwrap())
            .collect::<Vec<_>>()
    };
    let rows = decode(&output.stdout);
    let metrics = decode(&output.stderr);
    assert_eq!(rows.len(), 9, "{rows:?}");
    assert_eq!(rows[0]["result"], "');throw 1;//");
    assert_eq!(rows[1]["result"], 42);
    assert_eq!(rows[2]["error"], "js_name_taken");
    for row in &rows[3..6] {
        assert_eq!(row["error"], "js_scope_mismatch");
    }
    assert_eq!(rows[6]["error"], "js_arguments");
    assert_eq!(rows[7]["error"], "js_invalid_name");
    assert_eq!(rows[8]["result"], 42);
    assert_eq!(metrics[8]["delta"]["cmd"], "js");
    assert!(metrics[1]["input_bytes"].as_u64() < metrics[0]["input_bytes"].as_u64());
    let direct = binary()
        .args(["js", "--args", r#"{"n":21}"#, "args.n * 2"])
        .output()
        .unwrap();
    assert_eq!(
        serde_json::from_slice::<Value>(&direct.stdout).unwrap()["result"],
        42
    );
    let missing = binary()
        .args(["js", "--name", "read", "--pid", "12"])
        .output()
        .unwrap();
    assert_eq!(
        serde_json::from_slice::<Value>(&missing.stdout).unwrap()["error"],
        "js_name_unknown"
    );
}
