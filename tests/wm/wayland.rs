use super::{Bus, Duration, UnixListener, Value, binary, screen};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use wayland_protocols::ext::{
    foreign_toplevel_list::v1::server::{
        ext_foreign_toplevel_handle_v1::ExtForeignToplevelHandleV1 as Entry,
        ext_foreign_toplevel_list_v1::ExtForeignToplevelListV1 as Catalog,
    },
    workspace::v1::server::{
        ext_workspace_group_handle_v1::ExtWorkspaceGroupHandleV1 as Group,
        ext_workspace_handle_v1 as space,
        ext_workspace_manager_v1::ExtWorkspaceManagerV1 as Manager,
    },
};
use wayland_protocols_wlr::foreign_toplevel::v1::server::{
    zwlr_foreign_toplevel_handle_v1 as window,
    zwlr_foreign_toplevel_manager_v1::ZwlrForeignToplevelManagerV1 as Windows,
};
use wayland_server::{
    Client, DataInit, Dispatch, Display, DisplayHandle, GlobalDispatch, New, Resource,
    protocol::wl_seat::WlSeat,
};
type Window = window::ZwlrForeignToplevelHandleV1;
type Space = space::ExtWorkspaceHandleV1;
#[derive(Default)]
struct Fixture {
    pending: Option<(Window, std::time::Instant)>,
    active: u32,
    flags: Vec<u32>,
    duplicate: bool,
}
macro_rules! ignore {
    ($($kind:ty),*)=>{$(
        impl Dispatch<$kind,()> for Fixture {
            fn request(_:&mut Self,_:&Client,_:&$kind,_:<$kind as Resource>::Request,_:&(),_:&DisplayHandle,_:&mut DataInit<'_,Self>){}
        }
    )*}
}
ignore!(Manager, Windows, WlSeat, Group, Catalog, Entry);

impl GlobalDispatch<WlSeat, ()> for Fixture {
    fn bind(
        _: &mut Self,
        _: &DisplayHandle,
        _: &Client,
        r: New<WlSeat>,
        _: &(),
        init: &mut DataInit<'_, Self>,
    ) {
        init.init(r, ());
    }
}

impl GlobalDispatch<Manager, ()> for Fixture {
    fn bind(
        s: &mut Self,
        dh: &DisplayHandle,
        c: &Client,
        r: New<Manager>,
        _: &(),
        init: &mut DataInit<'_, Self>,
    ) {
        let manager = init.init(r, ());
        let group = c.create_resource::<Group, _, Self>(dh, 1, ()).unwrap();
        manager.workspace_group(&group);
        let removed = c.create_resource::<Space, _, Self>(dh, 1, 99).unwrap();
        manager.workspace(&removed);
        removed.removed();
        for n in [2u32, 1, 3] {
            let item = c.create_resource::<Space, _, Self>(dh, 1, n).unwrap();
            manager.workspace(&item);
            let label = if s.duplicate { 1 } else { n };
            item.name(format!("Desk {label}"));
            item.coordinates(label.to_ne_bytes().to_vec());
            if n != 3 {
                item.capabilities(space::WorkspaceCapabilities::Activate);
            }
            if n == s.active {
                item.state(space::State::Active);
            }
            group.workspace_enter(&item);
        }
        manager.done();
    }
}

impl Dispatch<Space, u32> for Fixture {
    fn request(
        s: &mut Self,
        _: &Client,
        _: &Space,
        req: space::Request,
        n: &u32,
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        if let space::Request::Activate = req {
            s.active = *n;
        }
    }
}

impl GlobalDispatch<Catalog, ()> for Fixture {
    fn bind(
        _: &mut Self,
        dh: &DisplayHandle,
        c: &Client,
        r: New<Catalog>,
        _: &(),
        init: &mut DataInit<'_, Self>,
    ) {
        let manager = init.init(r, ());
        let closed = c.create_resource::<Entry, _, Self>(dh, 1, ()).unwrap();
        manager.toplevel(&closed);
        closed.closed();
        let item = c.create_resource::<Entry, _, Self>(dh, 1, ()).unwrap();
        manager.toplevel(&item);
        item.identifier("opaque".into());
        item.app_id("fixture".into());
        item.title("Private".into());
        item.done();
    }
}

impl GlobalDispatch<Windows, ()> for Fixture {
    fn bind(
        s: &mut Self,
        dh: &DisplayHandle,
        c: &Client,
        r: New<Windows>,
        _: &(),
        init: &mut DataInit<'_, Self>,
    ) {
        let manager = init.init(r, ());
        for _ in 0..if s.duplicate { 2 } else { 1 } {
            let item = c.create_resource::<Window, _, Self>(dh, 3, ()).unwrap();
            manager.toplevel(&item);
            item.app_id("fixture".into());
            item.title("Private".into());
            item.state(s.flags.iter().flat_map(|v| v.to_ne_bytes()).collect());
            item.done();
            s.pending = Some((item, std::time::Instant::now()));
        }
    }
}

impl Dispatch<Window, ()> for Fixture {
    fn request(
        s: &mut Self,
        _: &Client,
        _: &Window,
        req: window::Request,
        _: &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        use window::Request::*;
        s.flags = match req {
            Activate { .. } => vec![2],
            SetFullscreen { .. } => vec![3],
            SetMinimized => vec![1],
            SetMaximized => vec![0],
            UnsetFullscreen | UnsetMinimized | UnsetMaximized => vec![],
            _ => panic!(),
        };
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn protocols_are_independent_and_duplicates_are_ambiguous() {
    let bus = Bus::new();
    let conn = bus.connect().await;
    screen(&conn, false).await;
    for mode in ["catalog", "duplicate", "wlr"] {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("wayland-test");
        let socket = UnixListener::bind(&path).unwrap();
        socket.set_nonblocking(true).unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let done = stop.clone();
        let server = std::thread::spawn(move || {
            let mut display = Display::<Fixture>::new().unwrap();
            let mut dh = display.handle();
            dh.create_global::<Fixture, Manager, _>(1, ());
            dh.create_global::<Fixture, WlSeat, _>(1, ());
            dh.create_global::<Fixture, Catalog, _>(1, ());
            if mode != "catalog" {
                dh.create_global::<Fixture, Windows, _>(3, ());
            }
            let mut state = Fixture {
                active: 1,
                duplicate: mode == "duplicate",
                ..Default::default()
            };
            while !done.load(Ordering::Acquire) {
                if let Ok((client, _)) = socket.accept() {
                    dh.insert_client(client, Arc::new(())).unwrap();
                }
                display.dispatch_clients(&mut state).unwrap();
                if state
                    .pending
                    .as_ref()
                    .is_some_and(|(_, t)| t.elapsed() >= Duration::from_millis(75))
                {
                    let (item, _) = state.pending.take().unwrap();
                    if item.is_alive() {
                        item.title("Renamed".into());
                        item.state(2u32.to_ne_bytes().to_vec());
                        item.done();
                    }
                }
                display.flush_clients().unwrap();
                std::thread::sleep(Duration::from_millis(1));
            }
        });
        let run = |args: &[&str]| {
            let out = binary()
                .env("DBUS_SESSION_BUS_ADDRESS", &bus.address)
                .env("WAYLAND_DISPLAY", &path)
                .args(args)
                .output()
                .unwrap();
            serde_json::from_slice::<Value>(&out.stdout).unwrap()
        };
        let list = run(&["toplevels", "--titles"]);
        let row = &list["items"][0];
        let id = row["id"]
            .as_str()
            .unwrap_or_else(|| panic!("{mode}: {list}"));
        assert_eq!(row["title"], "Private");
        assert!(!run(&["toplevels"]).to_string().contains("Private"));
        if mode == "catalog" {
            assert_eq!(
                run(&["wait", "--closed", &format!("{id}gone")])["matched"],
                true
            );
            assert_eq!(
                run(&["wait", "--window-active", id])["error"],
                "unsupported_action"
            );
            assert_eq!(run(&["window", id, "focus"])["error"], "unsupported_action");
        } else if mode == "duplicate" {
            assert_eq!(
                run(&["wait", "--window-active", id])["error"],
                "ambiguous_window"
            );
            assert_eq!(run(&["window", id, "focus"])["error"], "ambiguous_window");
            assert_eq!(run(&["workspace", "2"])["error"], "ambiguous_workspace");
        } else {
            assert_eq!(run(&["wait", "--window-active", id])["matched"], true);
            assert_eq!(
                run(&["wait", "--closed", id, "--timeout-ms", "150"])["error"],
                "condition_timeout"
            );
            for action in [
                "focus",
                "minimize",
                "restore",
                "maximize",
                "unmaximize",
                "fullscreen",
                "unfullscreen",
            ] {
                let result = run(&["window", id, action]);
                assert_eq!(result["verified"], true, "{action}: {result}");
            }
            assert_eq!(run(&["workspaces"])["current"], 1);
            assert_eq!(run(&["workspace", "2"])["current"], 2);
            assert_eq!(run(&["workspace", "3"])["error"], "unsupported_action");
            assert_eq!(run(&["workspace", "4"])["error"], "invalid_workspace");
        }
        stop.store(true, Ordering::Release);
        server.join().unwrap();
    }
}
