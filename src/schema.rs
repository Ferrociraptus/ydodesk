//! Project the transport schema rather than maintaining a second argument list.
use crate::{Command, Result};
use rmcp::schemars::{Schema, SchemaGenerator, json_schema};
use serde_json::{Value, json};
use std::sync::OnceLock;

fn operations() -> &'static [Value] {
    static ALL: OnceLock<Value> = OnceLock::new();
    let schema = ALL.get_or_init(|| {
        let settings = rmcp::schemars::generate::SchemaSettings::default()
            .with(|s| s.inline_subschemas = true);
        json!(settings.into_generator().into_root_schema_for::<Command>())
    });
    schema["oneOf"].as_array().expect("tagged Command schema")
}

// Keep discovery small. The same tagged enum still validates every request
// and supplies the detailed per-operation schema, including nested types.
pub fn command_index(_: &mut SchemaGenerator) -> Schema {
    let names: Vec<_> = operations()
        .iter()
        .map(|op| &op["properties"]["cmd"]["const"])
        .collect();
    json_schema!({
        "type":"object",
        "required":["cmd"],
        "properties":{"cmd":{"type":"string","enum":names}},
        "additionalProperties":true
    })
}

pub fn operation(name: &str) -> Result<&'static Value> {
    operations()
        .iter()
        .find(|o| o["properties"]["cmd"]["const"] == name)
        .ok_or("unknown_operation")
}

pub fn describe(name: &str) -> Result<Value> {
    let op = operation(name)?;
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
    if name == "app" {
        out["launch"] = json!({
            "cmd":"app","operation":"launch","query":"DESKTOP_ID","bind":"APP_ID"
        });
    }
    let example = match name {
        "window" => json!({"id":"@w1","action":"focus"}),
        "window-search" => json!({"active":true,"fields":["ref","pid","app_id"]}),
        "wait-player" => json!({"player":"PLAYER","status":"paused"}),
        "diagnose" => json!({"pid":123}),
        "verify-file" => json!({"path":"/tmp/example.txt","text":"example"}),
        "color" => json!({"red":"@1","green":"@2","blue":"@3","set":"#0088FF"}),
        "dialog" => json!({"action":"accept","id":"@4"}),
        "window-geometry" => json!({"id":"@w1","x":0,"width":"50%"}),
        "values" => json!({"ids":["@1","@2"],"set":[10,20]}),
        "strokes" => json!({"paths":[{"kind":"path","points":[[12,40],[40,40]]}],"space":"client"}),
        "keys" => json!({"chords":"ctrl+a Home"}),
        "transfer" => json!({"from":"@1","to":"@2"}),
        "screenshot" => json!({"region":"20,40,640,320","max_edge":320}),
        "gesture" => json!({"sequence":[{"key":"ctrl+f"},{"wait":100}]}),
        "mouse" => json!({"kind":"path","points":[[12,40],[40,40]],"space":"client"}),
        "observe" => json!({"checks":[{"text":"@1"},{"focused":"@2"}]}),
        "js" => {
            json!({"name":"lookup","pid":123,"args":{"label":"Apply"},"source":"desktop.ui({names:[args.label],fields:['id']}).items"})
        }
        "key" => json!({"chord":"ctrl+s"}),
        "type" => json!({"value":"example"}),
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

// Suggest only schema names. Avoid choosing between multiple unrecognized
// fields or equally plausible typos. Bound the cost of edit distance.
pub fn suggestion(data: &Value) -> Option<&'static str> {
    let op = operation(data["cmd"].as_str()?).ok()?;
    let fields = op["properties"].as_object()?;
    let input = data.as_object()?;
    let mut unknown = input.keys().filter(|key| !fields.contains_key(*key));
    let key = unknown.next()?;
    if key.len() > 64 || key.is_empty() || unknown.next().is_some() {
        return None;
    }
    let mut nearby = fields
        .keys()
        .filter(|field| !input.contains_key(*field) && strsim::osa_distance(field, key) == 1);
    if let Some(field) = nearby.next() {
        return nearby.next().is_none().then_some(field);
    }
    let mut missing = op["required"]
        .as_array()?
        .iter()
        .filter_map(Value::as_str)
        .filter(|field| !input.contains_key(*field));
    let field = missing.next()?;
    missing.next().is_none().then_some(field)
}

// Inspect only schema-defined keys. Neither the untrusted field nor its value
// may be copied into an error. Serde remains the validator.
pub fn explain(data: &Value, out: &mut Value) {
    let Some(op) = data["cmd"].as_str().and_then(|s| operation(s).ok()) else {
        return;
    };
    if let Some((field, expected)) = mismatch(op, data, String::new()) {
        out["field"] = json!(field);
        out["expected"] = expected;
    }
}

fn mismatch(spec: &Value, data: &Value, path: String) -> Option<(String, Value)> {
    if let Some(options) = spec["anyOf"].as_array() {
        let mut types = Vec::new();
        for option in options {
            let (field, expected) = mismatch(option, data, path.clone())?;
            if field != path {
                return Some((field, expected));
            }
            match expected {
                Value::Array(nested) => types.extend(nested),
                ty => types.push(ty),
            }
        }
        return Some((path, json!(types)));
    }
    let kind = if data.is_null() {
        "null"
    } else if data.is_boolean() {
        "boolean"
    } else if data.is_string() {
        "string"
    } else if data.is_array() {
        "array"
    } else if data.is_object() {
        "object"
    } else if data.is_i64() || data.is_u64() {
        "integer"
    } else {
        "number"
    };
    let accepts = |t: &Value| t == kind || (kind == "integer" && t == "number");
    let ty = &spec["type"];
    if !ty.is_null() && !accepts(ty) && !ty.as_array().is_some_and(|a| a.iter().any(accepts)) {
        return Some((path, ty.clone()));
    }
    if let Some(fields) = spec["properties"].as_object() {
        for (key, field) in fields {
            if let Some(value) = data.get(key) {
                let name = if path.is_empty() {
                    key.clone()
                } else {
                    format!("{path}.{key}")
                };
                if let Some(problem) = mismatch(field, value, name) {
                    return Some(problem);
                }
            }
        }
    }
    if let Some(items) = data.as_array() {
        return items
            .iter()
            .take(256)
            .enumerate()
            .find_map(|(i, v)| mismatch(&spec["items"], v, format!("{path}[{i}]")));
    }
    None
}

#[test]
fn field_diagnostics_are_schema_scoped() {
    for (data, field) in [
        (
            json!({"cmd":"window-geometry","id":"w","height":false}),
            "height",
        ),
        (json!({"cmd":"ui","pid":"secret"}), "pid"),
        (json!({"cmd":"values","ids":["x",7],"set":[0.5]}), "ids[1]"),
        (
            json!({"cmd":"expect","checks":[{"id":true}]}),
            "checks[0].id",
        ),
    ] {
        let mut out = json!({});
        explain(&data, &mut out);
        assert_eq!(out["field"], field, "{out}");
        if field == "height" {
            assert_eq!(out["expected"], json!(["integer", "string", "null"]));
        }
        assert!(!out["expected"].is_null());
        assert!(!out.to_string().contains("secret"));
    }
    let mut out = json!({});
    explain(&json!({"cmd":"ui","pid":null,"limit":5}), &mut out);
    explain(&json!({"cmd":"values","ids":["x"],"set":[0.5]}), &mut out);
    assert_eq!(out, json!({}));
}

#[test]
fn examples_decode() {
    for name in [
        "window-search",
        "window-geometry",
        "diagnose",
        "verify-file",
        "color",
        "dialog",
        "wait-player",
        "status",
        "ui",
        "gesture",
        "strokes",
        "values",
        "mouse",
        "observe",
        "js",
        "key",
        "type",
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
