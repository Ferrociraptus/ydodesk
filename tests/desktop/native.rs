use super::{Bus, binary};
use std::sync::atomic::{AtomicBool, Ordering};
use std::{
    io::{Read, Write},
    os::unix::net::UnixListener,
    process::Stdio,
    sync::Arc,
    time::{Duration, Instant},
};
use wayland_protocols::xdg::xdg_output::zv1::server::{
    zxdg_output_manager_v1 as outputs, zxdg_output_v1::ZxdgOutputV1 as Output,
};
use wayland_protocols_wlr::virtual_pointer::v1::server::{
    zwlr_virtual_pointer_manager_v1 as pointers, zwlr_virtual_pointer_v1 as pointer,
};
use wayland_server::{
    Client, DataInit, Dispatch, Display, DisplayHandle, GlobalDispatch, New, Resource,
    protocol::{wl_output::WlOutput, wl_seat::WlSeat},
};
mod keyboard {
    #[expect(
        clippy::single_component_path_imports,
        reason = "scanner resolves super::wayland_server"
    )]
    use wayland_server;
    use wayland_server::protocol::*;
    pub mod __interfaces {
        use wayland_server::protocol::__interfaces::*;
        wayland_scanner::generate_interfaces!("protocols/virtual-keyboard-unstable-v1.xml");
    }
    use self::__interfaces::*;
    wayland_scanner::generate_server_code!("protocols/virtual-keyboard-unstable-v1.xml");
}
use keyboard::{zwp_virtual_keyboard_manager_v1 as keyboards, zwp_virtual_keyboard_v1 as key};

type Keys = keyboards::ZwpVirtualKeyboardManagerV1;
type Pointers = pointers::ZwlrVirtualPointerManagerV1;
type Outputs = outputs::ZxdgOutputManagerV1;
#[derive(Default)]
struct Fixture(Vec<String>);
macro_rules! globals {
    ($($kind:ty),*)=>{$(
        impl GlobalDispatch<$kind,()> for Fixture {
            fn bind(_: &mut Self,_:&DisplayHandle,_:&Client,r:New<$kind>,_:&(),init:&mut DataInit<'_,Self>){init.init(r,());}
        }
    )*}
}
globals!(WlSeat, Keys, Pointers, Outputs);
impl GlobalDispatch<WlOutput, ()> for Fixture {
    fn bind(
        _: &mut Self,
        _: &DisplayHandle,
        _: &Client,
        resource: New<WlOutput>,
        _: &(),
        init: &mut DataInit<'_, Self>,
    ) {
        let output = init.init(resource, ());
        if output.version() >= 4 {
            output.name("TEST-1".into());
        }
    }
}
macro_rules! handle {
    ($kind:ty, $s:ident,$req:ident,$init:ident,$body:block)=>{
        impl Dispatch<$kind,()> for Fixture {
            fn request($s:&mut Self,_:&Client,_:&$kind,$req:<$kind as Resource>::Request,_:&(),_:&DisplayHandle,$init:&mut DataInit<'_,Self>)$body
        }
    }
}
handle!(WlSeat, _s, _r, _init, {});
handle!(WlOutput, _s, _r, _init, {});
handle!(Output, _s, _r, _init, {});
handle!(Outputs, _s, r, init, {
    if let outputs::Request::GetXdgOutput { id, .. } = r {
        let output = init.init(id, ());
        output.name("TEST-1".into());
        output.logical_position(-100, 20);
        output.logical_size(1920, 1080);
    }
});
handle!(Keys, _s, r, init, {
    let keyboards::Request::CreateVirtualKeyboard { id, .. } = r;
    init.init(id, ());
});
handle!(Pointers, _s, r, init, {
    if let pointers::Request::CreateVirtualPointer { id, .. } = r {
        init.init(id, ());
    }
});
handle!(key::ZwpVirtualKeyboardV1, s, r, _init, {
    match r {
        key::Request::Keymap { fd, size, .. } => {
            let mut map = String::new();
            std::fs::File::from(fd).read_to_string(&mut map).unwrap();
            assert!(map.starts_with("xkb_keymap") && map.ends_with('\0'));
            assert_eq!(map.len(), size as usize);
            s.0.push("map".into());
        }
        key::Request::Key { state, .. } => s.0.push(format!("key{state}")),
        key::Request::Modifiers { mods_depressed, .. } => s.0.push(format!("mods{mods_depressed}")),
        _ => (),
    }
});
handle!(pointer::ZwlrVirtualPointerV1, s, r, _init, {
    use pointer::Request::*;
    s.0.push(match r {
        MotionAbsolute {
            x,
            y,
            x_extent,
            y_extent,
            ..
        } => format!("{x},{y}/{x_extent},{y_extent}"),
        Motion { .. } => "move".into(),
        Button { button, .. } => format!("button{button}"),
        AxisDiscrete { discrete, .. } => format!("wheel{discrete}"),
        Frame => "frame".into(),
        _ => return,
    })
});

#[path = "capture.rs"]
mod capture;

struct Saver(Arc<AtomicBool>);

struct ScreenShotPeer;
type Options = std::collections::HashMap<String, zbus::zvariant::OwnedValue>;

#[zbus::interface(name = "org.kde.KWin.ScreenShot2")]
impl ScreenShotPeer {
    fn capture_area(
        &self,
        x: i32,
        y: i32,
        width: u32,
        height: u32,
        options: Options,
        fd: zbus::zvariant::OwnedFd,
    ) -> Options {
        assert_eq!((x, y), (-100, 20));
        assert!(!bool::try_from(&options["native-resolution"]).unwrap());
        assert!(matches!((width, height), (1, 1) | (1920, 1080)));
        let writer = std::os::fd::OwnedFd::from(fd);
        std::thread::spawn(move || {
            let mut socket = std::os::unix::net::UnixStream::from(writer);
            socket.set_nonblocking(false).unwrap();
            let row = [40, 50, 60, 255].repeat(width as usize);
            for _ in 0..height {
                socket.write_all(&row).unwrap();
            }
        });
        Options::from([
            ("width".into(), width.into()),
            ("height".into(), height.into()),
            ("stride".into(), (width * 4).into()),
            ("format".into(), 16u32.into()),
        ])
    }
}
#[zbus::interface(name = "org.freedesktop.ScreenSaver")]
impl Saver {
    fn get_active(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn direct_input_is_opt_in_and_uses_logical_coordinates() {
    let bus = Bus::new();
    let conn = bus.connect().await;
    let locked = Arc::new(AtomicBool::new(false));
    conn.request_name("org.freedesktop.ScreenSaver")
        .await
        .unwrap();
    conn.object_server()
        .at("/ScreenSaver", Saver(locked.clone()))
        .await
        .unwrap();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("socket");
    let listener = UnixListener::bind(&path).unwrap();
    listener.set_nonblocking(true).unwrap();
    let mut display = Display::<Fixture>::new().unwrap();
    let handle = display.handle();
    handle.create_global::<Fixture, WlSeat, _>(1, ());
    handle.create_global::<Fixture, WlOutput, _>(4, ());
    handle.create_global::<Fixture, Outputs, _>(3, ());
    let keys = handle.create_global::<Fixture, Keys, _>(1, ());
    let pointers = handle.create_global::<Fixture, Pointers, _>(2, ());
    let run = |backend: &str, args: &[&str], lines: &str| {
        let mut child = binary()
            .env("DBUS_SESSION_BUS_ADDRESS", &bus.address)
            .env("WAYLAND_DISPLAY", &path)
            .env("YDODESK_INPUT", backend)
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(lines.as_bytes())
            .unwrap();
        child
    };
    let mut pump = |mut child: std::process::Child| {
        let mut fixture = Fixture::default();
        let start = Instant::now();
        while child.try_wait().unwrap().is_none() {
            if let Ok((stream, _)) = listener.accept() {
                display
                    .handle()
                    .insert_client(stream, Arc::new(()))
                    .unwrap();
            }
            display.dispatch_clients(&mut fixture).unwrap();
            if fixture.0.iter().any(|e| e == "button273") {
                locked.store(true, Ordering::SeqCst);
            }
            display.flush_clients().unwrap();
            assert!(start.elapsed() < Duration::from_secs(8));
            std::thread::sleep(Duration::from_millis(1));
        }
        display.dispatch_clients(&mut fixture).unwrap();
        (
            String::from_utf8(child.wait_with_output().unwrap().stdout).unwrap(),
            fixture.0,
        )
    };
    conn.request_name("org.kde.KWin.ScreenShot2").await.unwrap();
    conn.object_server()
        .at("/org/kde/KWin/ScreenShot2", ScreenShotPeer)
        .await
        .unwrap();
    for args in [
        vec!["pixel", "0", "0", "--screen"],
        vec!["observe", r#"[{"pixel":[1,1]}]"#, "--screen"],
    ] {
        let child = binary()
            .env("DBUS_SESSION_BUS_ADDRESS", &bus.address)
            .env("WAYLAND_DISPLAY", &path)
            .env("YDODESK_CAPTURE", "kwin")
            .args(args)
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let (reply, _) = pump(child);
        assert!(reply.contains("#28323C"), "{reply}");
    }
    let batch = &["batch", "--control"];
    let (result, events) = pump(run(
        "wayland",
        batch,
        r#"{"cmd":"input-session","devices":"both"}
{"cmd":"key","chord":"ctrl+a"}
{"cmd":"move","dx":101,"dy":122,"absolute":true}
{"cmd":"drag","dx":2,"dy":-1,"duration_ms":270}
{"cmd":"scroll","steps":1}
{"cmd":"key","chord":"alt+super+q"}
{"cmd":"scroll","steps":-2,"horizontal":true}
{"cmd":"gesture","sequence":[{"wait":1},{"key":"shift+b"}]}
{"cmd":"type","value":"Ж!","delay_ms":2}
{"cmd":"input-session","devices":"close"}"#,
    ));
    assert!(
        result.contains("\"verified\":false") && result.contains("\"open\":false"),
        "{result}"
    );
    assert_eq!(
        events[..10],
        [
            "map",
            "map",
            "key1",
            "mods4",
            "key1",
            "key0",
            "key0",
            "mods0",
            "403,205/3840,2160",
            "frame"
        ]
    );
    assert_eq!(events.iter().filter(|s| *s == "button272").count(), 2);
    assert!(events.contains(&"wheel-2".into()));
    let text = "abcdefghijklmnopqrstuvwxyz0123456789Ж!a";
    let (result, events) = pump(run("wayland", &["type", text, "--delay-ms", "1"], ""));
    assert!(result.contains("\"sent\":true"), "{result}");
    assert_eq!(events.iter().filter(|s| *s == "map").count(), 3);
    assert_eq!(
        events.iter().filter(|s| *s == "key0").count(),
        text.chars().count()
    );
    let (reply, events) = pump(run(
        "wayland",
        batch,
        r#"{"cmd":"move","dx":"50%","dy":"100%","space":"output:TEST-1"}
{"cmd":"mouse","kind":"ellipse","space":"output:TEST-1","center":"400,300","radius":"40,60","segments":6,"duration_ms":0,"button":"left"}
{"cmd":"mouse","kind":"arc","center":"200,100","radius":"30","from":0,"to":180,"duration_ms":1}
{"cmd":"mouse","kind":"bezier","points":[[5,25],[30,40],[50,60],[70,80]],"duration_ms":0}
{"cmd":"mouse","kind":"path","points":[[30,60],[10,25]],"duration_ms":0}
{"cmd":"move","dx":101,"dy":94,"space":"client:0.996,0,28.1"}
{"cmd":"mouse","kind":"path","points":[[30,60],[500,0]],"space":"client:0.996,0,28.1","duration_ms":0}"#,
    ));
    assert!(reply.contains("[10,25]"), "{reply}");
    assert!(reply.contains("[498,28]"), "{reply}");
    assert!(events.contains(&"403,205/3840,2160".into()));
    assert!(events.contains(&"1921,2159/3840,2160".into()));
    assert_eq!(events.iter().filter(|e| *e == "button272").count(), 2);
    for (args, error) in [
        (vec!["mouse", "path", "--points", "[[1,2]]"], "invalid_path"),
        (
            vec!["move", "1", "1", "--space", "client:0,1,1"],
            "invalid_space",
        ),
        (
            vec!["move", "1", "1", "--space", "client:NaN,0,0"],
            "invalid_space",
        ),
        (
            vec!["mouse", "bezier", "--points", "[[1,2],[4,5]]"],
            "invalid_path",
        ),
        (
            vec!["mouse", "ellipse", "--radius", "0", "--center", "1,4"],
            "invalid_path",
        ),
        (
            vec!["mouse", "arc", "--radius", "1", "--center", "1,4"],
            "invalid_path",
        ),
        (
            vec!["mouse", "ellipse", "--segments", "61"],
            "invalid_segments",
        ),
        (
            vec!["mouse", "ellipse", "--duration-ms", "4801"],
            "invalid_duration",
        ),
        (
            vec![
                "mouse",
                "path",
                "--points",
                "[[1,2],[3,4]]",
                "--button",
                "fake",
            ],
            "invalid_button",
        ),
        (
            vec!["move", "100%", "101%", "--space", "output:TEST-1"],
            "invalid_coordinate",
        ),
        (
            vec!["move", "1920", "0", "--space", "output:TEST-1"],
            "outside_target",
        ),
        (
            vec!["move", "1", "0", "--space", "output:missing"],
            "layout_unavailable",
        ),
    ] {
        let (reply, ev) = pump(run("wayland", &args, ""));
        assert!(reply.contains(error) && ev.is_empty(), "{reply}");
    }
    for (args, error) in [
        (vec!["drag", "1920", "20", "--absolute"], "outside_output"),
        (
            vec!["move", "1", "20", "--absolute", "--duration-ms", "50"],
            "absolute_duration_unsupported",
        ),
        (vec!["move", "9999999", "0"], "invalid_motion"),
        (vec!["scroll", "9999999"], "invalid_scroll"),
    ] {
        let (reply, events) = pump(run("wayland", &args, ""));
        assert!(reply.contains(error) && events.is_empty(), "{reply}");
    }
    let (reply, _) = pump(run("wayland", &["outputs"], ""));
    assert!(reply.contains("\"virtual_pointer\":2"));
    let (reply, events) = pump(run(
        "wayland",
        batch,
        r#"{"cmd":"gesture","sequence":[{"down":"shift"},{"button-down":"right"},{"wait":150},{"button-up":"right"},{"up":"shift"}]}"#,
    ));
    assert!(reply.contains("outcome_unknown"), "{reply}");
    assert_eq!(events.iter().filter(|e| *e == "button273").count(), 2);
    assert!(
        events.ends_with(&["key0".into(), "mods0".into()]),
        "{events:?}"
    );
    locked.store(false, Ordering::SeqCst);
    handle.remove_global::<Fixture>(keys);
    handle.remove_global::<Fixture>(pointers);
    for (backend, args, error) in [
        ("other", vec!["key", "a"], "invalid_input_backend"),
        ("wayland", vec!["key", "a"], "virtual_keyboard_unavailable"),
        (
            "wayland",
            vec!["click", "left"],
            "virtual_pointer_unavailable",
        ),
    ] {
        assert!(pump(run(backend, &args, "")).0.contains(error));
    }
    handle.create_global::<Fixture, WlSeat, _>(1, ());
    assert!(
        pump(run("wayland", &["key", "a"], ""))
            .0
            .contains("single_seat_required")
    );
}
