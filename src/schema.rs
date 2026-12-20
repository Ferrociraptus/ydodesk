//! Project the transport schema rather than maintaining a second argument list.
use crate::{Command, Result};
use serde_json::{Value, json};
use std::sync::OnceLock;

pub fn describe(name: &str) -> Result<Value> {
    static ALL: OnceLock<Value> = OnceLock::new();
    let schema = ALL.get_or_init(|| {
        let settings = rmcp::schemars::generate::SchemaSettings::default()
            .with(|s| s.inline_subschemas = true);
        json!(settings.into_generator().into_root_schema_for::<Command>())
    });
    let op = schema["oneOf"]
        .as_array()
        .and_then(|ops| ops.iter().find(|o| o["properties"]["cmd"]["const"] == name))
        .ok_or("unknown_operation")?;
    let fields = op["properties"].as_object().ok_or("unknown_operation")?;
    let (required, optional): (Vec<_>, Vec<_>) = fields
        .keys()
        .filter(|s| s.as_str() != "cmd")
        .partition(|s| {
            op["required"]
                .as_array()
                .is_some_and(|a| a.iter().any(|k| k == s.as_str()))
        });
    let mut out = json!({"cmd":name,"required":required,"optional":optional});
    let example = match name {
        "values" => json!({"ids":["@1","@2"],"set":[10,20]}),
        "strokes" => json!({"paths":[{"kind":"path","points":[[12,40],[40,40]]}],"space":"client"}),
        "gesture" => json!({"sequence":[{"key":"ctrl+f"},{"wait":100}]}),
        "mouse" => json!({"kind":"path","points":[[12,40],[40,40]],"space":"client"}),
        "observe" => json!({"checks":[{"text":"@1"},{"focused":"@2"}]}),
        "js" => json!({"source":"desktop.ui({regions:true})"}),
        "fill" => json!({"id":"@1","value":"example","checks":[{"id":"@2","state":"enabled"}]}),
        "script" | "transaction" => json!({"steps":[{"cmd":"ui","active":true,"regions":true}]}),
        "ui" => json!({"active":true,"regions":true,"token_budget":240}),
        "target" => json!({"window":"@w1","recover":true}),
        "expect" => json!({"checks":[{"id":"@1","state":"focused"}]}),
        "find" => json!({"pid":123,"role":"entry","limit":4}),
        "read" => json!({"id":"@1","limit":80}),
        "act" => json!({"id":"@1","action":"Press"}),
        "wait" => json!({"id":"@1","state":"focused"}),
        "app" => json!({"operation":"search","query":"editor"}),
        "status" | "apps" | "snapshot" | "snapshot-diff" | "capabilities" | "outputs" => json!({}),
        _ => return Ok(out),
    };
    out["example"] = example;
    out["example"]["cmd"] = json!(name);
    Ok(out)
}

#[test]
fn examples_decode() {
    for name in [
        "status",
        "ui",
        "gesture",
        "strokes",
        "values",
        "mouse",
        "observe",
        "js",
        "fill",
        "script",
        "transaction",
        "target",
        "read",
        "act",
        "app",
        "wait",
        "find",
        "expect",
    ] {
        let op = describe(name).unwrap();
        serde_json::from_value::<Command>(op["example"].clone()).unwrap();
    }
    assert_eq!(
        describe("no-such-command").unwrap_err(),
        "unknown_operation"
    );
    assert_eq!(describe("window").unwrap()["cmd"], "window");
}
