//! Sway IPC. Only validated numeric IDs can enter command strings.
use super::{Request, Result, Value, json};
use std::path::Path;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::UnixStream,
};

async fn ipc(path: &Path, kind: u32, body: &str) -> Result<Value> {
    let mut socket = UnixStream::connect(path)
        .await
        .map_err(|_| "backend_unavailable")?;
    let error = if kind == 0 {
        "outcome_unknown"
    } else {
        "invalid_reply"
    };
    let mut request = b"i3-ipc".to_vec();
    request.extend((body.len() as u32).to_ne_bytes());
    request.extend(kind.to_ne_bytes());
    request.extend(body.as_bytes());
    socket.write_all(&request).await.map_err(|_| error)?;
    let mut header = [0; 14];
    socket.read_exact(&mut header).await.map_err(|_| error)?;
    let size = u32::from_ne_bytes(header[6..10].try_into().unwrap()) as usize;
    if &header[..6] != b"i3-ipc" || header[10..] != kind.to_ne_bytes() || size > 16 * 1024 * 1024 {
        return Err(error);
    }
    let mut data = vec![0; size];
    socket.read_exact(&mut data).await.map_err(|_| error)?;
    serde_json::from_slice(&data).map_err(|_| error)
}

fn collect<'a>(
    node: &'a Value,
    mut workspace: Option<i64>,
    screen: &'a Value,
    decorations: i64,
    titles: bool,
    rows: &mut Vec<Value>,
) {
    let screen = if node["type"] == "output" {
        &node["rect"]
    } else {
        screen
    };
    if node["type"] == "workspace" {
        workspace = node["num"].as_i64();
    }
    if node["pid"].is_number()
        && let Some(id) = node["id"].as_u64()
    {
        // Sway removes title bars from IPC rect. Move and resize use the full container.
        let mut frame = node["rect"].clone();
        if let (Some(y), Some(h), Some(title)) = (
            frame["y"].as_i64(),
            frame["height"].as_i64(),
            node["deco_rect"]["height"].as_i64(),
        ) {
            let extra = title.saturating_mul(decorations);
            frame["y"] = json!(y.saturating_sub(extra));
            frame["height"] = json!(h.saturating_add(extra));
        }
        let mut item = json!({"id":id.to_string(),"workspace":workspace,"pid":node["pid"],
            "class":node["window_properties"]["class"],"class_name":node["window_properties"]["instance"],
            "role":node["window_properties"]["window_role"], "geometry":frame, "screen":screen,
            "properties":{"fullscreen":node["fullscreen_mode"].as_u64().unwrap_or(0)>0},
            "app_id":node["app_id"].as_str().or(node["window_properties"]["class"].as_str()),
            "active":node["focused"], "fullscreen":node["fullscreen_mode"].as_u64().unwrap_or(0)>0,
            "actions":["focus","fullscreen","unfullscreen","move","close"]});
        let client = &node["window_rect"];
        let origin = |axis: &str| {
            node["rect"][axis]
                .as_i64()?
                .checked_add(client[axis].as_i64()?)
        };
        if let (Some(x), Some(y)) = (origin("x"), origin("y")) {
            item["client_geometry"] = json!({
                "x":x,"y":y,"width":client["width"],"height":client["height"]
            });
        }
        if titles {
            item["title"] = json!(
                node["name"]
                    .as_str()
                    .unwrap_or_default()
                    .chars()
                    .take(160)
                    .collect::<String>()
            );
        }
        rows.push(item);
    }
    for key in ["nodes", "floating_nodes"] {
        if let Some(children) = node[key].as_array() {
            let count = if key == "nodes" && node["layout"] == "stacked" {
                children.len() as i64
            } else {
                1
            };
            for child in children {
                collect(child, workspace, screen, count, titles, rows);
            }
        }
    }
}

pub(super) async fn call(path: &Path, req: &Request) -> Result<Value> {
    let n = req.number;
    if n > i32::MAX as u32 {
        return Err("invalid_workspace");
    }
    let command = match req.op {
        "spaces" => {
            let data = ipc(path, 1, "").await?;
            let items = data.as_array().ok_or("invalid_reply")?;
            let numbers: Vec<_> = items
                .iter()
                .map(|v| v["num"].as_i64().filter(|n| *n > 0))
                .collect();
            let current = items
                .iter()
                .position(|v| v["focused"] == true)
                .and_then(|i| numbers[i]);
            return Ok(json!({"count":items.len(),"current":current,"numbers":numbers}));
        }
        "list" => {
            let tree = ipc(path, 4, "").await?;
            if tree["type"] != "root" {
                return Err("invalid_reply");
            }
            let mut rows = Vec::new();
            collect(&tree, None, &Value::Null, 1, req.titles, &mut rows);
            return Ok(json!({"items":rows}));
        }
        "switch" => format!("workspace number {n}"),
        op => {
            let id = req.id.parse::<u64>().map_err(|_| "stale_id")?;
            let action = match op {
                "focus" => "focus".into(),
                "fullscreen" => "fullscreen enable".into(),
                "unfullscreen" => "fullscreen disable".into(),
                "move" => format!("move container to workspace number {n}"),
                "properties" if req.patch["fullscreen"].is_boolean() => {
                    if req.patch["fullscreen"] == true {
                        "fullscreen enable".into()
                    } else {
                        "fullscreen disable".into()
                    }
                }
                "geometry" => {
                    let mut parts = Vec::new();
                    if let (Some(w), Some(h)) =
                        (req.patch["width"].as_i64(), req.patch["height"].as_i64())
                    {
                        parts.push(format!("resize set {w} px {h} px"));
                    }
                    if let (Some(x), Some(y)) = (req.patch["x"].as_i64(), req.patch["y"].as_i64()) {
                        parts.push(format!("move absolute position {x} px {y} px"));
                    }
                    parts.join(", ")
                }
                "close" => "kill".into(),
                _ => return Err("unsupported_action"),
            };
            format!("[con_id={id}] {action}")
        }
    };
    let reply = ipc(path, 0, &command).await?;
    if !reply
        .as_array()
        .is_some_and(|rows| !rows.is_empty() && rows.iter().all(|r| r["success"] == true))
    {
        return Err("action_rejected");
    }
    Ok(json!({}))
}
