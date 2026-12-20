//! Native wlroots window management and ext-workspace-v1.
use super::{
    Action, Request, Response, Result, WindowInventory, WindowSnapshot, WorkspaceInventory,
    fingerprint,
};
use wayland_client::{
    Connection, Dispatch, Proxy, QueueHandle, WEnum, delegate_noop, event_created_child,
    protocol::{wl_registry as registry, wl_seat::WlSeat},
};
use wayland_protocols::ext::foreign_toplevel_list::v1::client::{
    ext_foreign_toplevel_handle_v1 as entry, ext_foreign_toplevel_list_v1 as catalog,
};
use wayland_protocols::ext::workspace::v1::client::{
    ext_workspace_group_handle_v1::ExtWorkspaceGroupHandleV1 as Group,
    ext_workspace_handle_v1 as space, ext_workspace_manager_v1 as manager,
};
type Catalog = catalog::ExtForeignToplevelListV1;
type Entry = entry::ExtForeignToplevelHandleV1;
use wayland_protocols_wlr::foreign_toplevel::v1::client::{
    zwlr_foreign_toplevel_handle_v1 as window, zwlr_foreign_toplevel_manager_v1 as windows,
};
type Window = window::ZwlrForeignToplevelHandleV1;
type Windows = windows::ZwlrForeignToplevelManagerV1;
type Space = space::ExtWorkspaceHandleV1;
type Manager = manager::ExtWorkspaceManagerV1;

#[derive(Default)]
struct Info {
    app: String,
    title: String,
    flags: Vec<u32>,
}
impl Info {
    fn id(&self) -> String {
        fingerprint((&self.app, &self.title))
    }
}
#[derive(Default)]
struct Desk {
    name: String,
    coords: Vec<u32>,
    active: bool,
    can_activate: bool,
}

#[derive(Default)]
struct Session {
    spaces: bool,
    manager: Option<Manager>,
    desks: Vec<(Space, Desk)>,
    available: bool,
    catalog: Option<(registry::WlRegistry, u32)>,
    entries: Vec<(Entry, Info, String)>,
    seats: Vec<WlSeat>,
    items: Vec<(Window, Info)>,
}

impl Dispatch<registry::WlRegistry, ()> for Session {
    fn event(
        s: &mut Self,
        r: &registry::WlRegistry,
        event: registry::Event,
        _: &(),
        _: &Connection,
        q: &QueueHandle<Self>,
    ) {
        if let registry::Event::Global {
            name,
            interface,
            version,
        } = event
        {
            match (s.spaces, interface.as_str()) {
                (true, "ext_workspace_manager_v1") => s.manager = Some(r.bind(name, 1, q, ())),
                (false, "wl_seat") => s.seats.push(r.bind(name, 1, q, ())),
                (false, "ext_foreign_toplevel_list_v1") => s.catalog = Some((r.clone(), name)),
                (false, "zwlr_foreign_toplevel_manager_v1") => {
                    r.bind::<Windows, _, _>(name, version.min(3), q, ());
                    s.available = true;
                }
                _ => {}
            }
        }
    }
}
delegate_noop!(Session: ignore WlSeat);
delegate_noop!(Session: ignore Group);

impl Dispatch<Catalog, ()> for Session {
    event_created_child!(Session,Catalog,[0=>(Entry,())]);
    fn event(
        s: &mut Self,
        _: &Catalog,
        event: catalog::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            catalog::Event::Toplevel { toplevel } => {
                s.entries.push((toplevel, Info::default(), String::new()))
            }
            catalog::Event::Finished => s.catalog = None,
            _ => {}
        }
    }
}
impl Dispatch<Entry, ()> for Session {
    fn event(
        s: &mut Self,
        h: &Entry,
        event: entry::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let Some((_, info, id)) = s.entries.iter_mut().find(|(k, _, _)| k == h) {
            match event {
                entry::Event::AppId { app_id } => info.app = app_id,
                entry::Event::Title { title } => info.title = title,
                entry::Event::Identifier { identifier } => *id = identifier,
                entry::Event::Closed => s.entries.retain(|(k, _, _)| k != h),
                _ => {}
            }
        }
    }
}

impl Dispatch<Manager, ()> for Session {
    event_created_child!(Session,Manager,[0=>(Group,()),1=>(Space,())]);
    fn event(
        s: &mut Self,
        _: &Manager,
        event: manager::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            manager::Event::Workspace { workspace } => s.desks.push((workspace, Desk::default())),
            manager::Event::Finished => s.manager = None,
            _ => {}
        }
    }
}

fn words(bytes: &[u8]) -> Vec<u32> {
    bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|w| u32::from_ne_bytes(*w))
        .collect()
}

impl Dispatch<Space, ()> for Session {
    fn event(
        s: &mut Self,
        h: &Space,
        event: space::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let Some((_, d)) = s.desks.iter_mut().find(|(k, _)| k == h) {
            match event {
                space::Event::Name { name } => d.name = name,
                space::Event::Coordinates { coordinates } => d.coords = words(&coordinates),
                space::Event::State {
                    state: WEnum::Value(v),
                } => d.active = v.contains(space::State::Active),
                space::Event::Capabilities {
                    capabilities: WEnum::Value(v),
                } => d.can_activate = v.contains(space::WorkspaceCapabilities::Activate),
                space::Event::Removed => s.desks.retain(|(k, _)| k != h),
                _ => {}
            }
        }
    }
}
impl Dispatch<Windows, ()> for Session {
    event_created_child!(Session,Windows,[0=>(Window,())]);
    fn event(
        s: &mut Self,
        _: &Windows,
        event: windows::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            windows::Event::Toplevel { toplevel } => s.items.push((toplevel, Info::default())),
            windows::Event::Finished => s.available = false,
            _ => {}
        }
    }
}
impl Dispatch<Window, ()> for Session {
    fn event(
        s: &mut Self,
        h: &Window,
        event: window::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let Some((_, i)) = s.items.iter_mut().find(|(k, _)| k == h) {
            match event {
                window::Event::AppId { app_id } => i.app = app_id,
                window::Event::Title { title } => i.title = title,
                window::Event::State { state } => i.flags = words(&state),
                window::Event::Closed => s.items.retain(|(k, _)| k != h),
                _ => {}
            }
        }
    }
}

impl Session {
    fn workspaces(&mut self, req: &Request) -> Result<Response> {
        let manager = self.manager.as_ref().ok_or("workspaces_unavailable")?;
        self.desks
            .sort_by(|(_, a), (_, b)| (&a.coords, &a.name).cmp(&(&b.coords, &b.name)));
        let active: Vec<_> = self
            .desks
            .iter()
            .enumerate()
            .filter(|(_, (_, d))| d.active)
            .map(|(i, _)| i as u32 + 1)
            .collect();
        let current = if active.len() == 1 {
            active.first().copied()
        } else {
            None
        };
        let can_activate: Vec<_> = self
            .desks
            .iter()
            .enumerate()
            .filter(|(_, (_, d))| d.can_activate)
            .map(|(i, _)| i as u32 + 1)
            .collect();
        if let Request::Switch(n) = req {
            let (handle, target) = self.desks.get(*n as usize - 1).ok_or("invalid_workspace")?;
            if !target.can_activate {
                return Err("unsupported_action");
            }
            if self
                .desks
                .iter()
                .filter(|(_, d)| d.coords == target.coords && d.name == target.name)
                .count()
                != 1
            {
                return Err("ambiguous_workspace");
            }
            handle.activate();
            manager.commit();
            return Ok(Response::Accepted);
        }
        Ok(Response::Workspaces(WorkspaceInventory {
            count: self.desks.len(),
            current,
            active: Some(active),
            can_activate: Some(can_activate),
            ..Default::default()
        }))
    }

    fn windows(&self, req: &Request) -> Result<Response> {
        use Action::*;
        let list = |items, protocol: &str| {
            Ok(Response::Windows(WindowInventory {
                items,
                protocol: Some(protocol.into()),
                ..Default::default()
            }))
        };
        if !self.available {
            if self.catalog.is_none() {
                return Err("windows_unavailable");
            }
            let Request::List { titles } = req else {
                return Err("unsupported_action");
            };
            let rows = self
                .entries
                .iter()
                .map(|(_, i, id)| WindowSnapshot {
                    id: id.clone(),
                    app_id: Some(i.app.clone()),
                    title: titles.then(|| i.title.chars().take(160).collect()),
                    ..Default::default()
                })
                .collect();
            return list(rows, "ext-foreign-toplevel-list-v1");
        }
        if let Request::List { titles } = req {
            let mut rows = Vec::new();
            for (handle, i) in &self.items {
                let mut actions = vec![Minimize, Restore, Maximize, Unmaximize];
                if self.seats.len() == 1 {
                    actions.push(Focus);
                }
                if handle.version() >= 2 {
                    actions.extend([Fullscreen, Unfullscreen]);
                }
                rows.push(WindowSnapshot {
                    id: i.id(),
                    app_id: Some(i.app.clone()),
                    actions,
                    active: Some(i.flags.contains(&2)),
                    minimized: Some(i.flags.contains(&1)),
                    maximized: Some(i.flags.contains(&0)),
                    fullscreen: Some(i.flags.contains(&3)),
                    title: titles.then(|| i.title.chars().take(160).collect()),
                    ..Default::default()
                });
            }
            return list(rows, "wlr-foreign-toplevel-management");
        }
        let Request::Change { id, action, .. } = req else {
            return Err("unsupported_action");
        };
        // This protocol lacks stable cross-connection IDs. Never act on duplicate fingerprints.
        let mut targets = self.items.iter().filter(|(_, i)| i.id() == *id);
        let (w, _) = targets.next().ok_or("stale_id")?;
        if targets.next().is_some() {
            return Err("ambiguous_window");
        }
        match action {
            Focus if self.seats.len() == 1 => w.activate(&self.seats[0]),
            Minimize => w.set_minimized(),
            Restore => w.unset_minimized(),
            Maximize => w.set_maximized(),
            Unmaximize => w.unset_maximized(),
            Fullscreen if w.version() >= 2 => w.set_fullscreen(None),
            Unfullscreen if w.version() >= 2 => w.unset_fullscreen(),
            _ => return Err("unsupported_action"),
        }
        Ok(Response::Accepted)
    }
}

fn connect(spaces: bool) -> Result<(Connection, wayland_client::EventQueue<Session>, Session)> {
    let conn = Connection::connect_to_env().map_err(|_| {
        if spaces {
            "workspaces_unavailable"
        } else {
            "windows_unavailable"
        }
    })?;
    let mut queue = conn.new_event_queue();
    conn.display().get_registry(&queue.handle(), ());
    let mut s = Session {
        spaces,
        ..Default::default()
    };
    queue.roundtrip(&mut s).map_err(|_| "wayland_failed")?;
    if !s.available
        && let Some((registry, name)) = &s.catalog
    {
        registry.bind::<Catalog, _, _>(*name, 1, &queue.handle(), ());
    }
    queue.roundtrip(&mut s).map_err(|_| "wayland_failed")?;
    Ok((conn, queue, s))
}

// Follow the original handle, even if its title changes during the wait.
pub(super) async fn observe(id: &str, closed: bool) -> Result<()> {
    let bad = "wayland_failed";
    let (conn, mut queue, mut state) = tokio::task::spawn_blocking(|| connect(false))
        .await
        .map_err(|_| bad)??;
    let wlr = state.available;
    if !wlr && (!closed || state.catalog.is_none()) {
        return Err("unsupported_action");
    }
    let mut hits = state.items.iter().filter(|(_, info)| info.id() == id);
    let handle = hits.next().map(|(h, _)| h.clone());
    if hits.next().is_some() {
        return Err("ambiguous_window");
    }
    let fd = crate::display::ready_socket(&conn)?;
    loop {
        queue.dispatch_pending(&mut state).map_err(|_| bad)?;
        if wlr != state.available || (!wlr && state.catalog.is_none()) {
            return Err("windows_unavailable");
        }
        let current = state.items.iter().find(|(h, _)| Some(h) == handle.as_ref());
        let present = if wlr {
            current.is_some()
        } else {
            state.entries.iter().any(|(_, _, key)| key == id)
        };
        if closed && !present || !closed && current.is_some_and(|(_, info)| info.flags.contains(&2))
        {
            return Ok(());
        }
        if !present {
            return Err("stale_id");
        }
        crate::display::read_events(&fd, &queue).await?;
    }
}

pub(super) fn call(req: Request) -> Result<Response> {
    let spaces = matches!(req, Request::Workspaces | Request::Switch(_));
    let (_, mut queue, mut s) = connect(spaces)?;
    let result = if spaces {
        s.workspaces(&req)?
    } else {
        s.windows(&req)?
    };
    if !matches!(req, Request::List { .. } | Request::Workspaces) {
        queue.roundtrip(&mut s).map_err(|_| "outcome_unknown")?;
    }
    Ok(result)
}
