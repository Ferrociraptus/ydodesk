//! EWMH on Xfwm, Openbox, Muffin and compatible window managers.
use super::{Request, Result, Value, backend::DesktopBackend, fingerprint, json};
use crate::x11::{BAD, X11DisplayConnection};
use std::sync::Arc;
use x11rb::protocol::xproto::*;

x11rb::atom_manager! {
    Atoms: Cookies {
        _NET_SUPPORTED, _NET_SUPPORTING_WM_CHECK, _NET_CLIENT_LIST, _NET_ACTIVE_WINDOW,
        _NET_WM_PID, _NET_WM_NAME, _NET_WM_DESKTOP, _NET_CURRENT_DESKTOP,
        _NET_NUMBER_OF_DESKTOPS, _NET_CLOSE_WINDOW, _NET_WM_STATE, _NET_WM_STATE_FULLSCREEN,
    }
}

pub(super) struct X11WindowManagerBackend(Arc<X11WindowManagerConnection>);
struct X11WindowManagerConnection {
    display: X11DisplayConnection,
    atoms: Atoms,
    owner: u32,
}

impl X11WindowManagerBackend {
    pub(super) async fn open() -> Result<Self> {
        tokio::task::spawn_blocking(|| {
            let display = X11DisplayConnection::open()?;
            let atoms = Atoms::new(&display.bus)
                .map_err(|_| BAD)?
                .reply()
                .map_err(|_| BAD)?;
            let mut connection = X11WindowManagerConnection {
                display,
                atoms,
                owner: 0,
            };
            connection.owner = connection
                .first_property_value(connection.display.root, atoms._NET_SUPPORTING_WM_CHECK)
                .ok_or("x11_window_manager_unavailable")?;
            Ok(Self(Arc::new(connection)))
        })
        .await
        .map_err(|_| BAD)?
    }
}

#[async_trait::async_trait]
impl DesktopBackend for X11WindowManagerBackend {
    fn name(&self) -> &'static str {
        "x11"
    }
    fn stamp(&self) -> String {
        fingerprint((
            std::env::var("DISPLAY").ok(),
            self.0.display.root,
            self.0.owner,
        ))
    }
    fn pointer_readback(&self) -> bool {
        true
    }
    async fn request(&self, req: Request) -> Result<Value> {
        let connection = self.0.clone();
        tokio::task::spawn_blocking(move || connection.request(req))
            .await
            .map_err(|_| BAD)?
    }
}

impl X11WindowManagerConnection {
    fn property(&self, window: Window, atoms: Atom) -> Result<GetPropertyReply> {
        self.display
            .bus
            .get_property(false, window, atoms, AtomEnum::ANY, 0, 1024)
            .map_err(|_| BAD)?
            .reply()
            .map_err(|_| BAD)
    }
    fn first_property_value(&self, window: Window, atoms: Atom) -> Option<u32> {
        self.property(window, atoms).ok()?.value32()?.next()
    }
    fn property_values(&self, window: Window, atoms: Atom) -> Result<Vec<u32>> {
        let reply = self.property(window, atoms)?;
        if reply.bytes_after != 0 {
            return Err("incomplete_inventory");
        }
        Ok(reply.value32().into_iter().flatten().collect())
    }
    fn request(&self, req: Request) -> Result<Value> {
        let root = self.display.root;
        let atoms = &self.atoms;
        let bus = &self.display.bus;
        if self.first_property_value(root, atoms._NET_SUPPORTING_WM_CHECK) != Some(self.owner)
            || self.first_property_value(self.owner, atoms._NET_SUPPORTING_WM_CHECK)
                != Some(self.owner)
        {
            return Err("stale_id");
        }
        if req.op == "pointer" {
            let (x, y) = self.display.pointer()?;
            return Ok(json!({"x":x,"y":y}));
        }
        let count = self
            .first_property_value(root, atoms._NET_NUMBER_OF_DESKTOPS)
            .unwrap_or_default();
        if req.op == "spaces" {
            let current = self
                .first_property_value(root, atoms._NET_CURRENT_DESKTOP)
                .and_then(|n| n.checked_add(1))
                .ok_or("workspaces_unavailable")?;
            return Ok(json!({"current":current,"count":count}));
        }
        let supported = self.property_values(root, atoms._NET_SUPPORTED)?;
        let clients = self.property_values(root, atoms._NET_CLIENT_LIST)?;
        let id = |window| {
            format!(
                "{}-{}",
                window,
                self.first_property_value(window, atoms._NET_WM_PID)
                    .unwrap_or_default()
            )
        };
        if req.op == "list" {
            let active = self.first_property_value(root, atoms._NET_ACTIVE_WINDOW);
            let mut actions = vec![];
            for (op, key) in [
                ("focus", atoms._NET_ACTIVE_WINDOW),
                ("move", atoms._NET_WM_DESKTOP),
                ("close", atoms._NET_CLOSE_WINDOW),
                ("fullscreen", atoms._NET_WM_STATE_FULLSCREEN),
                ("unfullscreen", atoms._NET_WM_STATE_FULLSCREEN),
            ] {
                if supported.contains(&key) {
                    actions.push(op);
                }
            }
            let mut items = Vec::new();
            for window in clients.into_iter().take(257) {
                let class = self.property(window, AtomEnum::WM_CLASS.into())?.value;
                let field = |i| {
                    class.split(|b| *b == 0).nth(i).map(|connection| {
                        String::from_utf8_lossy(connection)
                            .chars()
                            .take(120)
                            .collect::<String>()
                    })
                };
                let geometry = bus
                    .get_geometry(window)
                    .map_err(|_| BAD)?
                    .reply()
                    .map_err(|_| BAD)?;
                let reply = bus
                    .translate_coordinates(window, root, 0, 0)
                    .map_err(|_| BAD)?
                    .reply()
                    .map_err(|_| BAD)?;
                let client = json!({"x":reply.dst_x,"y":reply.dst_y,"width":geometry.width,"height":geometry.height});
                let mut row = json!({"id":id(window),"pid":self.first_property_value(window,atoms._NET_WM_PID),"app_id":field(1),"class":field(1),"class_name":field(0),"active":Some(window)==active,"actions":actions,"client_geometry":client,
                    "fullscreen":self.property_values(window,atoms._NET_WM_STATE)?.contains(&atoms._NET_WM_STATE_FULLSCREEN),
                    "workspace":self.first_property_value(window,atoms._NET_WM_DESKTOP).and_then(|n|n.checked_add(1))});
                if req.titles {
                    let mut title = self.property(window, atoms._NET_WM_NAME)?.value;
                    if title.is_empty() {
                        title = self.property(window, AtomEnum::WM_NAME.into())?.value;
                    }
                    row["title"] = json!(
                        String::from_utf8_lossy(&title)
                            .chars()
                            .take(160)
                            .collect::<String>()
                    );
                }
                items.push(row);
            }
            return Ok(json!({"items":items}));
        }
        if matches!(req.op, "switch" | "move") && !(1..=count).contains(&req.number) {
            return Err("invalid_workspace");
        }
        let window = if req.op == "switch" {
            root
        } else {
            clients
                .into_iter()
                .find(|&window| id(window) == req.id)
                .ok_or("stale_id")?
        };
        let (atom, data) = match req.op {
            "focus" => (atoms._NET_ACTIVE_WINDOW, [2, 0, 0, 0, 0]),
            "close" => (atoms._NET_CLOSE_WINDOW, [0, 2, 0, 0, 0]),
            "move" => (atoms._NET_WM_DESKTOP, [req.number - 1, 2, 0, 0, 0]),
            "switch" => (atoms._NET_CURRENT_DESKTOP, [req.number - 1, 0, 0, 0, 0]),
            "fullscreen" | "unfullscreen" => (
                atoms._NET_WM_STATE,
                [
                    u32::from(req.op == "fullscreen"),
                    atoms._NET_WM_STATE_FULLSCREEN,
                    0,
                    2,
                    0,
                ],
            ),
            _ => return Err("unsupported_action"),
        };
        if !supported.contains(&atom) {
            return Err("unsupported_action");
        }
        let e = ClientMessageEvent::new(32, window, atom, data);
        bus.send_event(
            false,
            root,
            EventMask::SUBSTRUCTURE_NOTIFY | EventMask::SUBSTRUCTURE_REDIRECT,
            e,
        )
        .map_err(|_| "outcome_unknown")?
        .check()
        .map_err(|_| "outcome_unknown")?;
        Ok(json!({}))
    }
}
