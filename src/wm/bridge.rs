use super::{Request, Response, Result, WindowPatch, WorkspaceInventory};
use serde::Deserialize;

#[derive(serde::Serialize)]
#[serde(untagged)]
enum Operation {
    Name(&'static str),
    Action(super::Action),
}

#[derive(serde::Serialize)]
struct WireRequest<'a> {
    op: Operation,
    id: &'a str,
    number: u32,
    titles: bool,
    patch: Option<&'a WindowPatch>,
}

fn encode(req: &Request) -> WireRequest<'_> {
    let (op, id, number, titles, patch) = match req {
        Request::Lock => (Operation::Name("lock"), "", 0, false, None),
        Request::List { titles } => (Operation::Name("list"), "", 0, *titles, None),
        Request::Pointer => (Operation::Name("pointer"), "", 0, false, None),
        Request::Workspaces => (Operation::Name("spaces"), "", 0, false, None),
        Request::Switch(n) => (Operation::Name("switch"), "", *n, false, None),
        Request::Change {
            id,
            action,
            workspace,
        } => (
            Operation::Action(*action),
            id.as_str(),
            workspace.unwrap_or_default(),
            false,
            None,
        ),
        Request::Patch { id, patch } => {
            let name = match patch {
                WindowPatch::Geometry(_) => "geometry",
                WindowPatch::Properties(_) => "properties",
            };
            (Operation::Name(name), id.as_str(), 0, false, Some(patch))
        }
    };
    WireRequest {
        op,
        id,
        number,
        titles,
        patch,
    }
}

fn decode(req: &Request, text: &str) -> Result<Response> {
    #[derive(Deserialize)]
    struct Envelope {
        error: Option<String>,
        locked: Option<bool>,
    }
    let invalid = "invalid_reply";
    if !text.trim_start().starts_with('{') {
        return Err(invalid);
    }
    let envelope: Envelope = serde_json::from_str(text).map_err(|_| invalid)?;
    if let Some(error) = envelope.error {
        return Err(match error.as_str() {
            "stale_id" => "stale_id",
            "invalid_workspace" => "invalid_workspace",
            "unsupported_action" => "unsupported_action",
            "locked" => "locked",
            _ => "action_rejected",
        });
    }
    match req {
        Request::Lock => Ok(Response::Lock(envelope.locked)),
        Request::List { .. } => serde_json::from_str(text)
            .map(Response::Windows)
            .map_err(|_| invalid),
        Request::Pointer => serde_json::from_str(text)
            .map(Response::Pointer)
            .map_err(|_| invalid),
        Request::Workspaces => serde_json::from_str(text)
            .map(Response::Workspaces)
            .map_err(|_| invalid),
        Request::Change { .. } | Request::Patch { .. } | Request::Switch(_) => {
            Ok(Response::Accepted)
        }
    }
}
use std::io::Write;
use std::sync::Mutex;
use std::time::Duration;
use tokio::sync::oneshot;
use zbus::{Connection, Proxy, message::Header};

const ENDPOINT: &str = "/org/ydodesk/Windows";
const INTERFACE: &str = "org.ydodesk.Windows";

pub(super) async fn workspaces(
    bus: &Connection,
    owner: &str,
    number: Option<u32>,
) -> Result<Response> {
    let manager = Proxy::new(
        bus,
        owner,
        "/VirtualDesktopManager",
        "org.kde.KWin.VirtualDesktopManager",
    )
    .await
    .map_err(|_| "workspaces_unavailable")?;
    let kwin = Proxy::new(bus, owner, "/KWin", "org.kde.KWin")
        .await
        .map_err(|_| "workspaces_unavailable")?;
    let count: u32 = manager
        .get_property("count")
        .await
        .map_err(|_| "workspaces_unavailable")?;
    if let Some(n) = number {
        if !(1..=count).contains(&n) || n > i32::MAX as u32 {
            return Err("invalid_workspace");
        }
        let accepted: bool = kwin
            .call("setCurrentDesktop", &(n as i32,))
            .await
            .map_err(|_| "outcome_unknown")?;
        if !accepted {
            return Err("action_rejected");
        }
    }
    let current: i32 = kwin.call("currentDesktop", &()).await.map_err(|_| {
        if number.is_some() {
            "outcome_unknown"
        } else {
            "workspaces_unavailable"
        }
    })?;
    if number.is_some_and(|n| n as i32 != current) {
        return Err("outcome_unknown");
    }
    Ok(Response::Workspaces(WorkspaceInventory {
        backend: "kwin",
        count: count as usize,
        current: Some(current as u32),
        ..Default::default()
    }))
}

pub(super) async fn gnome(bus: &Connection, owner: &str, req: &Request) -> Result<Response> {
    let proxy = Proxy::new(bus, owner, ENDPOINT, INTERFACE)
        .await
        .map_err(|_| "backend_unavailable")?;
    let request = serde_json::to_string(&encode(req)).map_err(|_| "invalid_command")?;
    let text: String = proxy
        .call("Request", &(request,))
        .await
        .map_err(|e| match e {
            zbus::Error::MethodError(name, ..)
                if matches!(
                    name.as_str(),
                    "org.freedesktop.DBus.Error.UnknownMethod"
                        | "org.freedesktop.DBus.Error.UnknownObject"
                        | "org.freedesktop.DBus.Error.UnknownInterface"
                ) =>
            {
                "gnome_extension_required"
            }
            _ => "outcome_unknown",
        })?;
    decode(req, &text)
}

struct Reply {
    owner: String,
    sender: Mutex<Option<oneshot::Sender<String>>>,
}

#[zbus::interface(name = "org.ydodesk.Windows")]
impl Reply {
    fn finish(&self, result: String, #[zbus(header)] header: Header<'_>) {
        if header.sender().is_some_and(|s| s.as_str() == self.owner)
            && let Some(sender) = self.sender.lock().unwrap().take()
        {
            let _ = sender.send(result);
        }
    }
}

pub(super) async fn kwin(bus: &Connection, owner: &str, req: &Request) -> Result<Response> {
    // One callback object and private script per request. No installed plugin or user-supplied code.
    let tmp = tempfile::Builder::new()
        .suffix(".js")
        .tempfile()
        .map_err(|_| "script_unavailable")?;
    let file = tmp.path().to_str().ok_or("script_unavailable")?;
    let destination = bus.unique_name().ok_or("no_session_bus")?.as_str();
    let tag = super::fingerprint(file);
    let path = format!("{ENDPOINT}/r{tag}");
    #[derive(serde::Serialize)]
    struct Payload<'a> {
        bus: &'a str,
        path: &'a str,
        request: WireRequest<'a>,
    }
    let payload = serde_json::to_string(&Payload {
        bus: destination,
        path: &path,
        request: encode(req),
    })
    .map_err(|_| "invalid_command")?;
    writeln!(
        tmp.as_file(),
        "const input = {payload};\n{}",
        include_str!("kwin.js")
    )
    .map_err(|_| "script_unavailable")?;
    let manager = Proxy::new(bus, owner, "/Scripting", "org.kde.kwin.Scripting")
        .await
        .map_err(|_| "backend_unavailable")?;
    let (sender, receiver) = oneshot::channel();
    bus.object_server()
        .at(
            path.as_str(),
            Reply {
                owner: owner.to_owned(),
                sender: Mutex::new(Some(sender)),
            },
        )
        .await
        .map_err(|_| "backend_unavailable")?;
    let plugin = format!("ydodesk_{tag}");
    let index: i32 = manager
        .call("loadScript", &(file, &plugin))
        .await
        .map_err(|_| "script_unavailable")?;
    if index < 0 {
        return Err("script_unavailable");
    }
    let run = async {
        let handle = format!("/Scripting/Script{index}");
        let script = Proxy::new(bus, owner, handle.as_str(), "org.kde.kwin.Script")
            .await
            .map_err(|_| "script_unavailable")?;
        script
            .call::<_, _, ()>("run", &())
            .await
            .map_err(|_| "outcome_unknown")?;
        let text = receiver.await.map_err(|_| "outcome_unknown")?;
        decode(req, &text)
    };
    let reply = tokio::time::timeout(Duration::from_millis(1200), run).await;
    let _ = manager.call::<_, _, bool>("unloadScript", &(plugin,)).await;
    let _ = bus.object_server().remove::<Reply, _>(path.as_str()).await;
    reply.map_err(|_| "outcome_unknown")?
}

#[test]
fn validate_window_fields_before_use() {
    let req = Request::List { titles: false };
    for row in [
        r#"{"id":7}"#,
        r#"{"id":"a","active":"false"}"#,
        r#"{"id":"a","actions":["invalid"]}"#,
        r#"{"id":"a","geometry":{"x":1e30,"y":0,"width":20,"height":3}}"#,
    ] {
        assert!(matches!(
            decode(&req, &format!(r#"{{"items":[{row}]}}"#)),
            Err("invalid_reply")
        ));
    }
    let Ok(Response::Windows(list)) = decode(
        &req,
        r#"{"items":[{"id":"a","geometry":{"x":-4.6,"y":0,"width":20,"height":3}},{"id":"b","active":false}]}"#,
    ) else {
        panic!()
    };
    assert_eq!(list.items[0].active, None);
    assert_eq!(list.items[0].geometry.unwrap().x, -5);
    assert_eq!(list.items[1].active, Some(false));
}
