use super::{Request, Result, Value};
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
) -> Result<Value> {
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
    Ok(serde_json::json!({"backend":"kwin","count":count,"current":current}))
}

pub(super) async fn gnome(bus: &Connection, owner: &str, req: &Request) -> Result<Value> {
    let proxy = Proxy::new(bus, owner, ENDPOINT, INTERFACE)
        .await
        .map_err(|_| "backend_unavailable")?;
    let request = serde_json::to_string(req).map_err(|_| "invalid_command")?;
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
    serde_json::from_str(&text).map_err(|_| "invalid_reply")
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

pub(super) async fn kwin(bus: &Connection, owner: &str, req: &Request) -> Result<Value> {
    // One callback object and private script per request. No installed plugin or user-supplied code.
    let tmp = tempfile::Builder::new()
        .suffix(".js")
        .tempfile()
        .map_err(|_| "script_unavailable")?;
    let file = tmp.path().to_str().ok_or("script_unavailable")?;
    let destination = bus.unique_name().ok_or("no_session_bus")?.as_str();
    let tag = super::fingerprint(file);
    let path = format!("{ENDPOINT}/r{tag}");
    let payload = serde_json::json!({"bus":destination,"path":path,"request":req});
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
        serde_json::from_str(&text).map_err(|_| "invalid_reply")
    };
    let reply = tokio::time::timeout(Duration::from_millis(1200), run).await;
    let _ = manager.call::<_, _, bool>("unloadScript", &(plugin,)).await;
    let _ = bus.object_server().remove::<Reply, _>(path.as_str()).await;
    reply.map_err(|_| "outcome_unknown")?
}
