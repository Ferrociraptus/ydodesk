use super::*;
use std::os::unix::fs::FileExt;
use wayland_protocols_wlr::screencopy::v1::server::{
    zwlr_screencopy_frame_v1 as frame, zwlr_screencopy_manager_v1 as manager,
};
use wayland_server::protocol::{
    wl_buffer::WlBuffer,
    wl_shm::{self, Format, WlShm},
    wl_shm_pool::{self, WlShmPool},
};

type Manager = manager::ZwlrScreencopyManagerV1;
type Frame = frame::ZwlrScreencopyFrameV1;
globals!(WlShm, Manager);
handle!(WlBuffer, _s, _r, _init, {});
handle!(WlShm, _s, r, init, {
    if let wl_shm::Request::CreatePool { id, fd, size } = r {
        assert_eq!(size, 16);
        let file = std::fs::File::from(fd);
        file.write_all_at(&0xff123456u32.to_ne_bytes(), 0).unwrap();
        file.write_all_at(&0xffabcdefu32.to_ne_bytes(), 8).unwrap();
        init.init(id, ());
    }
});
handle!(WlShmPool, _s, r, init, {
    if let wl_shm_pool::Request::CreateBuffer { id, stride, .. } = r {
        assert_eq!(stride, 8);
        init.init(id, ());
    }
});
handle!(Manager, _s, r, init, {
    use manager::Request::*;
    match r {
        CaptureOutput {
            frame,
            overlay_cursor: 0,
            ..
        } => init.init(frame, ()).buffer(Format::Xrgb8888, 1, 2, 8),
        CaptureOutputRegion {
            frame,
            overlay_cursor: 0,
            x,
            y: 5,
            width: 1,
            height: 2,
            ..
        } => {
            let f = init.init(frame, ());
            match x {
                1 => f.buffer(Format::Abgr8888, 1, 2, 8),
                2 => f.failed(),
                3 => f.buffer(Format::Rgb565, 1, 2, 8),
                4 => f.buffer(Format::Argb8888, 1, 2, 3),
                5 => f.buffer(Format::Argb8888, 8192, 8192, 32768),
                _ => panic!(),
            }
        }
        _ => panic!(),
    }
});
impl Dispatch<Frame, ()> for Fixture {
    fn request(
        _: &mut Self,
        _: &Client,
        f: &Frame,
        r: frame::Request,
        _: &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        if let frame::Request::Copy { .. } = r {
            f.flags(frame::Flags::YInvert);
            f.ready(0, 1, 0);
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn native_screenshots() {
    let bus = Bus::new();
    let conn = crate::accessibility::capture_fixture(&bus).await;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("socket");
    let source = dir.path().join("full.png");
    let mut image = image::RgbImage::new(1920, 1080);
    image.put_pixel(1, 5, image::Rgb([7, 9, 11]));
    image.save(&source).unwrap();
    conn.request_name("org.freedesktop.portal.Desktop")
        .await
        .unwrap();
    conn.object_server()
        .at(
            "/org/freedesktop/portal/desktop",
            crate::vision::Capture(format!("file://{}", source.display())),
        )
        .await
        .unwrap();
    let listener = UnixListener::bind(&path).unwrap();
    listener.set_nonblocking(true).unwrap();
    let mut display = Display::<Fixture>::new().unwrap();
    let h = display.handle();
    let mut run = |backend: &str, args: &[&str]| {
        let mut child = binary()
            .env("DBUS_SESSION_BUS_ADDRESS", &bus.address)
            .env("XDG_RUNTIME_DIR", dir.path())
            .env("WAYLAND_DISPLAY", &path)
            .env("YDODESK_CAPTURE", backend)
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        if args.first() == Some(&"batch") {
            let mut input = child.stdin.take().unwrap();
            writeln!(
                input,
                "{{\"cmd\":\"ui\",\"pid\":{},\"all\":true}}",
                std::process::id()
            )
            .unwrap();
            writeln!(
                input,
                "{{\"cmd\":\"screenshot\",\"element\":\"@3\",\"allow_full_screen\":{}}}",
                backend == "portal"
            )
            .unwrap();
        }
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
            display.flush_clients().unwrap();
            assert!(start.elapsed() < Duration::from_secs(12));
            std::thread::sleep(Duration::from_millis(1));
        }
        let out = child.wait_with_output().unwrap();
        serde_json::from_str::<serde_json::Value>(
            std::str::from_utf8(&out.stdout)
                .unwrap()
                .lines()
                .last()
                .unwrap(),
        )
        .unwrap()
    };
    let full = &["screenshot"];
    assert_eq!(run("bad", full)["error"], "invalid_capture_backend");
    assert_eq!(
        run("portal", &["screenshot", "--output", "A"])["error"],
        "native_capture_required"
    );
    assert_eq!(run("wayland", full)["error"], "screencopy_unavailable");
    h.create_global::<Fixture, Manager, _>(3, ());
    h.create_global::<Fixture, WlShm, _>(1, ());
    h.create_global::<Fixture, WlOutput, _>(4, ());
    assert_eq!(
        run(
            "wayland",
            &["screenshot", "--output", "TEST-1", "--region", "1,5,1,2"]
        )["error"],
        "layout_unavailable"
    );
    h.create_global::<Fixture, Outputs, _>(3, ());
    let inventory = run("wayland", &["outputs"]);
    let monitor = &inventory["outputs"][0];
    assert_eq!(monitor["logical_position"], serde_json::json!([-100, 20]));
    assert_eq!(monitor["logical_size"], serde_json::json!([1920, 1080]));
    assert_eq!(inventory["wayland_capture"]["screencopy"], 3);
    assert_eq!(
        run("portal", &["screenshot", "--element", "ID"])["error"],
        "full_screen_consent_required"
    );
    for backend in ["wayland", "portal"] {
        let tile = run(backend, &["batch", "--control"]);
        assert_eq!(tile["region"], serde_json::json!([1, 5, 1, 2]), "{tile}");
        let img = image::open(tile["path"].as_str().unwrap())
            .unwrap()
            .to_rgb8();
        assert_eq!(img.dimensions(), (1, 2));
        if backend == "portal" {
            assert_eq!(tile["source_path"], source.to_str().unwrap());
            assert_eq!(img.get_pixel(0, 0).0, [7, 9, 11]);
        }
    }
    let shot = run("wayland", full);
    let file = shot["path"].as_str().unwrap();
    let img = image::open(file).unwrap().to_rgb8();
    assert_eq!(img.as_raw(), &[0xab, 0xcd, 0xef, 0x12, 0x34, 0x56]);
    let found = run(
        "wayland",
        &["locate", file, "--screen", "--output", "TEST-1"],
    );
    assert_eq!(found["paths"], serde_json::json!([]), "{found}");
    let mut part = |region: &str| {
        run(
            "wayland",
            &["screenshot", "--output", "TEST-1", "--region", region],
        )
    };
    let tile = part("1,5,1,2");
    let img = image::open(tile["path"].as_str().unwrap())
        .unwrap()
        .to_rgb8();
    assert_eq!(img.as_raw(), &[0xef, 0xcd, 0xab, 0x56, 0x34, 0x12]);
    for (x, error) in [
        (2, "capture_failed"),
        (3, "unsupported_format"),
        (4, "invalid_buffer"),
        (5, "invalid_buffer"),
        (1920, "invalid_region"),
    ] {
        assert_eq!(part(&format!("{x},5,1,2"))["error"], error);
    }
    assert_eq!(
        run("wayland", &["screenshot", "--output", "wrong"])["error"],
        "output_not_found"
    );
    h.create_global::<Fixture, WlOutput, _>(4, ());
    assert_eq!(run("wayland", full)["error"], "ambiguous_output");
}
