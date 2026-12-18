use super::binary;
use std::os::unix::net::UnixListener;
use std::process::Stdio;
use std::sync::Arc;
use std::time::{Duration, Instant};
use wayland_server::{
    Client, DataInit, Dispatch, Display, DisplayHandle, GlobalDispatch, New,
    protocol::wl_output::{Mode, Request, WlOutput},
};

struct Compositor;

impl GlobalDispatch<WlOutput, ()> for Compositor {
    fn bind(
        _: &mut Self,
        _: &DisplayHandle,
        _: &Client,
        resource: New<WlOutput>,
        _: &(),
        init: &mut DataInit<'_, Self>,
    ) {
        let output = init.init(resource, ());
        output.name("Virtual-1".into());
        output.scale(2);
        output.mode(Mode::Current, 3840, 2160, 60000);
        output.mode(Mode::Preferred, 1920, 1080, 59940);
        output.done();
    }
}

impl Dispatch<WlOutput, ()> for Compositor {
    fn request(
        _: &mut Self,
        _: &Client,
        _: &WlOutput,
        _: Request,
        _: &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
    }
}

#[test]
fn current_mode_is_not_overwritten_by_preferred() {
    let dir = tempfile::tempdir().unwrap();
    let socket = dir.path().join("wayland-test");
    let listener = UnixListener::bind(&socket).unwrap();
    let mut display = Display::<Compositor>::new().unwrap();
    display
        .handle()
        .create_global::<Compositor, WlOutput, _>(4, ());
    let mut child = binary()
        .env("WAYLAND_DISPLAY", &socket)
        .arg("outputs")
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let stream = listener.accept().unwrap().0;
    let _client = display
        .handle()
        .insert_client(stream, Arc::new(()))
        .unwrap();
    let start = Instant::now();
    while child.try_wait().unwrap().is_none() {
        assert!(start.elapsed() < Duration::from_secs(8));
        display.dispatch_clients(&mut Compositor).unwrap();
        display.flush_clients().unwrap();
        std::thread::sleep(Duration::from_millis(1));
    }
    let output = child.wait_with_output().unwrap();
    let data: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(
        data["outputs"][0],
        serde_json::json!({"name":"Virtual-1","scale":2,"pixels":[3840,2160],"refresh_mhz":60000})
    );
}
