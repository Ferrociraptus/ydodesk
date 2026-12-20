//! Sway IPC. Only validated numeric IDs can enter command strings.
use super::*;
use serde::Deserialize;
use std::path::Path;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::UnixStream,
};

async fn ipc<T: serde::de::DeserializeOwned>(path: &Path, kind: u32, body: &str) -> Result<T> {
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

#[derive(Deserialize, Default)]
struct XProperties {
    class: Option<String>,
    instance: Option<String>,
    window_role: Option<String>,
}
#[derive(Deserialize)]
struct Decoration {
    height: i64,
}
#[derive(Deserialize, Default)]
#[serde(default)]
struct Node {
    #[serde(rename = "type")]
    kind: Option<String>,
    id: Option<u64>,
    pid: Option<u32>,
    name: Option<String>,
    num: Option<i64>,
    layout: Option<String>,
    rect: Option<Rectangle>,
    window_rect: Option<Rectangle>,
    deco_rect: Option<Decoration>,
    app_id: Option<String>,
    window_properties: Option<XProperties>,
    focused: Option<bool>,
    fullscreen_mode: Option<u32>,
    nodes: Vec<Node>,
    floating_nodes: Vec<Node>,
}

fn collect(
    node: Node,
    mut workspace: Option<i64>,
    mut screen: Option<Rectangle>,
    decorations: i64,
    titles: bool,
    rows: &mut Vec<WindowSnapshot>,
) {
    match node.kind.as_deref() {
        Some("output") => screen = node.rect,
        Some("workspace") => workspace = node.num,
        _ => {}
    }
    if let (Some(pid), Some(id)) = (node.pid, node.id) {
        // Sway excludes title bars from IPC rect. Commands use the full container.
        let mut geometry = node.rect;
        if let (Some(frame), Some(title)) = (&mut geometry, node.deco_rect) {
            let extra = title.height.saturating_mul(decorations);
            frame.y = frame.y.saturating_sub(extra);
            frame.height = frame.height.saturating_add(extra);
        }
        let client_geometry = node.window_rect.and_then(|client| {
            Some(Rectangle {
                x: node.rect?.x.checked_add(client.x)?,
                y: node.rect?.y.checked_add(client.y)?,
                ..client
            })
        });
        let fullscreen = node.fullscreen_mode.unwrap_or_default() > 0;
        let props = node.window_properties.unwrap_or_default();
        rows.push(WindowSnapshot {
            id: id.to_string(),
            workspace,
            pid: Some(pid),
            app_id: node.app_id.or_else(|| props.class.clone()),
            class: props.class,
            class_name: props.instance,
            role: props.window_role,
            geometry,
            screen,
            properties: [(WindowProperty::Fullscreen, fullscreen)].into(),
            active: node.focused,
            fullscreen: Some(fullscreen),
            actions: vec![
                Action::Focus,
                Action::Fullscreen,
                Action::Unfullscreen,
                Action::Move,
                Action::Close,
            ],
            client_geometry,
            title: titles.then(|| node.name.unwrap_or_default().chars().take(160).collect()),
            ..Default::default()
        });
    }
    let count = if node.layout.as_deref() == Some("stacked") {
        node.nodes.len() as i64
    } else {
        1
    };
    for (children, n) in [(node.nodes, count), (node.floating_nodes, 1)] {
        for child in children {
            collect(child, workspace, screen, n, titles, rows);
        }
    }
}

#[derive(Deserialize)]
struct Workspace {
    num: i64,
    focused: bool,
}
#[derive(Deserialize)]
struct Ack {
    success: bool,
}

pub(super) async fn call(path: &Path, req: &Request) -> Result<Response> {
    let number = |n: u32| i32::try_from(n).map_err(|_| "invalid_workspace");
    let command = match req {
        Request::Workspaces => {
            let items: Vec<Workspace> = ipc(path, 1, "").await?;
            let numbers: Vec<_> = items
                .iter()
                .map(|w| u32::try_from(w.num).ok().filter(|n| *n > 0))
                .collect();
            let current = items
                .iter()
                .position(|w| w.focused)
                .and_then(|i| numbers[i]);
            return Ok(Response::Workspaces(WorkspaceInventory {
                count: items.len(),
                current,
                numbers: Some(numbers),
                ..Default::default()
            }));
        }
        Request::List { titles } => {
            let tree: Node = ipc(path, 4, "").await?;
            if tree.kind.as_deref() != Some("root") {
                return Err("invalid_reply");
            }
            let mut items = Vec::new();
            collect(tree, None, None, 1, *titles, &mut items);
            return Ok(Response::Windows(WindowInventory {
                items,
                ..Default::default()
            }));
        }
        Request::Switch(n) => format!("workspace number {}", number(*n)?),
        Request::Change { id, .. } | Request::Patch { id, .. } => {
            let id = id.parse::<u64>().map_err(|_| "stale_id")?;
            let action = match req {
                Request::Change { action, .. } => match action {
                    Action::Focus => "focus".into(),
                    Action::Fullscreen => "fullscreen enable".into(),
                    Action::Unfullscreen => "fullscreen disable".into(),
                    Action::Close => "kill".into(),
                    Action::Move => {
                        let Request::Change {
                            workspace: Some(n), ..
                        } = req
                        else {
                            return Err("invalid_workspace");
                        };
                        format!("move container to workspace number {}", number(*n)?)
                    }
                    _ => return Err("unsupported_action"),
                },
                Request::Patch {
                    patch: WindowPatch::Properties(p),
                    ..
                } => {
                    if *p
                        .get(&WindowProperty::Fullscreen)
                        .ok_or("unsupported_action")?
                    {
                        "fullscreen enable".into()
                    } else {
                        "fullscreen disable".into()
                    }
                }
                Request::Patch {
                    patch: WindowPatch::Geometry(p),
                    ..
                } => {
                    let mut parts = Vec::new();
                    if let (Some(w), Some(h)) = (p.get(&Axis::Width), p.get(&Axis::Height)) {
                        parts.push(format!("resize set {w} px {h} px"));
                    }
                    if let (Some(x), Some(y)) = (p.get(&Axis::X), p.get(&Axis::Y)) {
                        parts.push(format!("move absolute position {x} px {y} px"));
                    }
                    parts.join(", ")
                }
                _ => return Err("unsupported_action"),
            };
            format!("[con_id={id}] {action}")
        }
        _ => return Err("unsupported_action"),
    };
    let reply: Vec<Ack> = ipc(path, 0, &command).await?;
    if reply.is_empty() || !reply.iter().all(|r| r.success) {
        return Err("action_rejected");
    }
    Ok(Response::Accepted)
}
