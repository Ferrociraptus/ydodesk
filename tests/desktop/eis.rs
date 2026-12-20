//! Private protocol peer. No compositor, physical device or user configuration.
use super::{Bus, binary, screen};
use reis::{
    eis,
    handshake::EisHandshaker,
    request::{DeviceCapability as Cap, EisRequest, EisRequestConverter},
};
use std::{
    io::Write,
    os::{fd::OwnedFd, unix::net::UnixStream},
    process::Stdio,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

#[derive(Clone, Default)]
struct Peer(Arc<Mutex<Vec<&'static str>>>);

#[zbus::interface(name = "org.kde.KWin.EIS.RemoteDesktop")]
impl Peer {
    #[zbus(name = "connectToEIS")]
    fn connect(&self, mask: i32) -> (zbus::zvariant::OwnedFd, i32) {
        assert_eq!(mask, 3);
        let (sender, receiver) = UnixStream::pair().unwrap();
        let log = self.clone();
        std::thread::spawn(move || log.serve(receiver));
        (OwnedFd::from(sender).into(), 1)
    }
}

impl Peer {
    fn serve(self, socket: UnixStream) {
        let ctx = eis::Context::new(socket).unwrap();
        let mut hello = EisHandshaker::new(&ctx, 1);
        let mut converter: Option<EisRequestConverter> = None;
        let end = Instant::now() + Duration::from_secs(12);
        while Instant::now() < end {
            match ctx.read() {
                Err(_) => return,
                Ok(0) => std::thread::sleep(Duration::from_millis(1)),
                _ => (),
            }
            while let Some(reis::PendingRequestResult::Request(req)) = ctx.pending_request() {
                if let Some(server) = &mut converter {
                    server.handle_request(req).unwrap();
                    while let Some(event) = server.next_request() {
                        let name = match event {
                            EisRequest::Bind(b) => {
                                b.seat
                                    .add_device(
                                        Some("fixture"),
                                        eis::device::DeviceType::Virtual,
                                        b.capabilities,
                                        |_| {},
                                    )
                                    .resumed();
                                continue;
                            }
                            EisRequest::KeyboardKey(_) => "key",
                            EisRequest::Button(_) => "button",
                            EisRequest::PointerMotion(_) => "move",
                            EisRequest::PointerMotionAbsolute(_) => "absolute",
                            EisRequest::ScrollDiscrete(_) => "scroll",
                            EisRequest::Disconnect => return,
                            _ => continue,
                        };
                        self.0.lock().unwrap().push(name);
                    }
                } else if let Some(reply) = hello.handle_request(req).unwrap() {
                    let server = EisRequestConverter::new(&ctx, reply, 1);
                    let _ = server.handle().add_seat(
                        Some("private"),
                        Cap::Keyboard
                            | Cap::Button
                            | Cap::Pointer
                            | Cap::PointerAbsolute
                            | Cap::Scroll,
                    );
                    converter = Some(server);
                }
            }
            if ctx.flush().is_err() {
                return;
            }
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn typed_input_reaches_private_peer() {
    let bus = Bus::new();
    let conn = bus.connect().await;
    screen(&conn, false).await;
    let peer = Peer::default();
    conn.request_name("org.kde.KWin").await.unwrap();
    conn.object_server()
        .at("/org/kde/KWin/EIS/RemoteDesktop", peer.clone())
        .await
        .unwrap();
    conn.request_name("org.gnome.Shell").await.unwrap();
    conn.object_server()
        .at("/org/ydodesk/Windows", super::input::Cursor)
        .await
        .unwrap();
    let dir = tempfile::tempdir().unwrap();
    let command = || {
        let mut cmd = binary();
        cmd.env("DBUS_SESSION_BUS_ADDRESS", &bus.address)
            // Use the fixture's independent cursor readback service.
            .env("YDODESK_WM", "gnome")
            .env("XDG_CONFIG_HOME", dir.path());
        cmd
    };
    assert!(
        command()
            .args(["--set-input-backend", "kwin"])
            .output()
            .unwrap()
            .status
            .success()
    );
    let mut child = command()
        .args(["batch", "--control"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(
            br#"{"cmd":"input-session","devices":"both"}
{"cmd":"key","chord":"a"}
{"cmd":"move","dx":3,"dy":5,"duration_ms":0}
{"cmd":"move","dx":20,"dy":2,"absolute":true,"duration_ms":0}
{"cmd":"click","button":"left"}
{"cmd":"scroll","steps":1}
{"cmd":"input-session","devices":"close"}"#,
        )
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stdout)
    );
    let events = peer.0.lock().unwrap();
    assert_eq!(events.iter().filter(|n| **n == "key").count(), 2);
    assert_eq!(events.iter().filter(|n| **n == "button").count(), 2);
    for expected in ["absolute", "move", "scroll"] {
        assert!(events.contains(&expected), "{events:?}");
    }
}
