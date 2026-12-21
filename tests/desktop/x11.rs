use super::{Bus, binary, screen};
use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use x11rb::{
    COPY_DEPTH_FROM_PARENT, connection::Connection, protocol::xproto::*,
    wrapper::ConnectionExt as _,
};

struct VirtualDisplay(Child);
impl Drop for VirtualDisplay {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn native_x11_on_private_display() {
    let xvfb = std::env::var_os("YDODESK_TEST_XVFB").unwrap_or_else(|| "Xvfb".into());
    let server = Command::new(xvfb)
        .args([
            "-displayfd",
            "1",
            "-nolisten",
            "tcp",
            "-noreset",
            "-screen",
            "0",
            "640x480x24",
            "-screen",
            "1",
            "120x120x16",
        ])
        .stdout(Stdio::piped())
        .spawn();
    if server
        .as_ref()
        .is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
    {
        eprintln!("Xvfb required for X11 coverage");
        return;
    }
    let mut server = VirtualDisplay(server.unwrap());
    let number = BufReader::new(server.0.stdout.take().unwrap())
        .lines()
        .next()
        .unwrap()
        .unwrap()
        .parse::<u32>()
        .unwrap();
    let display = format!(":{number}");
    let bus = Bus::new();
    let connection = bus.connect().await;
    screen(&connection, false).await;
    let dir = tempfile::tempdir().unwrap();
    for (mixed, expected) in [(true, "x11_unavailable"), (false, "unsupported_format")] {
        let mut cmd = binary();
        if !mixed {
            cmd.env_remove("WAYLAND_DISPLAY");
        }
        let output = cmd
            .env_remove("SSH_CONNECTION")
            .env("XDG_SESSION_TYPE", "x11")
            .env("DISPLAY", format!("{display}.1"))
            .env("DBUS_SESSION_BUS_ADDRESS", &bus.address)
            .env("YDODESK_CAPTURE", "x11")
            .args(["pixel", "0", "0", "--screen"])
            .output()
            .unwrap();
        assert_eq!(
            serde_json::from_slice::<serde_json::Value>(&output.stdout).unwrap()["error"],
            expected
        );
    }
    let run = |args: &[&str]| {
        let output = binary()
            .env_remove("WAYLAND_DISPLAY")
            .env_remove("SSH_CONNECTION")
            .env("XDG_SESSION_TYPE", "x11")
            .env("DISPLAY", &display)
            .env("XDG_RUNTIME_DIR", dir.path())
            .env("DBUS_SESSION_BUS_ADDRESS", &bus.address)
            .env("YDODESK_INPUT", "x11")
            .env("YDODESK_CAPTURE", "x11")
            .args(args)
            .output()
            .unwrap();
        serde_json::from_slice::<serde_json::Value>(&output.stdout).unwrap()
    };
    let (client, index) = x11rb::connect(Some(&display)).unwrap();
    let root = client.setup().roots[index].root;
    let window = client.generate_id().unwrap();
    let mask = EventMask::KEY_PRESS
        | EventMask::KEY_RELEASE
        | EventMask::BUTTON_PRESS
        | EventMask::BUTTON_RELEASE;
    client
        .create_window(
            COPY_DEPTH_FROM_PARENT,
            window,
            root,
            0,
            0,
            200,
            200,
            0,
            WindowClass::INPUT_OUTPUT,
            0,
            &CreateWindowAux::new()
                .background_pixel(0x102030)
                .event_mask(mask),
        )
        .unwrap();
    client.map_window(window).unwrap();
    client
        .set_input_focus(InputFocus::PARENT, window, 0u32)
        .unwrap();
    let atom = |name: &str| {
        client
            .intern_atom(false, name.as_bytes())
            .unwrap()
            .reply()
            .unwrap()
            .atom
    };
    let set = |w, name: &str, values: &[u32]| {
        client
            .change_property32(PropMode::REPLACE, w, atom(name), AtomEnum::CARDINAL, values)
            .unwrap()
            .check()
            .unwrap()
    };
    for w in [window, root] {
        set(w, "_NET_SUPPORTING_WM_CHECK", &[window]);
    }
    set(
        root,
        "_NET_SUPPORTED",
        &[
            "_NET_ACTIVE_WINDOW",
            "_NET_WM_DESKTOP",
            "_NET_CURRENT_DESKTOP",
            "_NET_WM_STATE",
            "_NET_WM_STATE_FULLSCREEN",
            "_NET_CLOSE_WINDOW",
        ]
        .map(atom),
    );
    set(root, "_NET_CLIENT_LIST", &[window]);
    set(root, "_NET_ACTIVE_WINDOW", &[window]);
    set(root, "_NET_CURRENT_DESKTOP", &[0]);
    set(root, "_NET_NUMBER_OF_DESKTOPS", &[2]);
    set(window, "_NET_WM_PID", &[222]);
    set(window, "_NET_WM_DESKTOP", &[0]);
    set(window, "_NET_WM_STATE", &[atom("_NET_WM_STATE_FULLSCREEN")]);
    let list = run(&["toplevels", "--titles"]);
    assert_eq!(list["backend"], "x11", "{list}");
    let id = list["items"][0]["id"].as_str().unwrap();
    assert_eq!(run(&["workspaces"])["current"], 1);
    assert_eq!(run(&["workspace", "1"])["current"], 1);
    assert_eq!(run(&["workspace", "3"])["error"], "invalid_workspace");
    for action in ["focus", "fullscreen"] {
        assert_eq!(run(&["window", id, action])["verified"], true);
    }
    assert_eq!(
        run(&["window", id, "move", "--workspace", "1"])["verified"],
        true
    );
    assert_eq!(run(&["window", id, "close"])["error"], "outcome_unknown");
    assert_eq!(run(&["outputs"])["outputs"][0]["name"], "root");
    assert_eq!(run(&["input-session", "both"])["backend"], "x11");
    assert_eq!(
        run(&["move", "50", "51", "--absolute", "--duration-ms", "20"])["verified"],
        true
    );
    assert_eq!(run(&["pointer"])["y"], 51);
    assert_eq!(run(&["move", "1", "2"])["sent"], true);
    assert_eq!(run(&["key", "ctrl+a"])["sent"], true);
    assert_eq!(run(&["keys", "ctrl+a Home"])["sent"], true);
    assert_eq!(run(&["keys", "a unknown_key"])["error"], "invalid_key");
    assert_eq!(run(&["click", "left", "--count", "2"])["sent"], true);
    assert_eq!(run(&["scroll", "2"])["sent"], true);
    for button in ["right", "middle"] {
        assert_eq!(run(&["click", button])["sent"], true);
    }
    assert_eq!(run(&["move", "100000", "1"])["error"], "invalid_coordinate");
    assert_eq!(
        run(&["move", "900", "1", "--absolute"])["error"],
        "outcome_unknown"
    );
    assert_eq!(run(&["scroll", "121"])["error"], "invalid_count");
    let mut events = vec![];
    while let Some(e) = client.poll_for_event().unwrap() {
        events.push(e.response_type());
    }
    assert!(events.windows(4).any(|s| s == [2, 2, 3, 3]), "{events:?}");
    assert!(events.windows(2).any(|s| s == [4, 5]));
    assert_eq!(run(&["pixel", "4", "5", "--screen"])["hex"], "#102030");
    assert_eq!(
        run(&["screenshot", "--region", "1,2,3,4"])["backend"],
        "x11"
    );
    let thumb = run(&["screenshot", "--region", "0,0,320,160", "--max-edge", "96"]);
    assert_eq!(thumb["original_size"], serde_json::json!([320, 160]));
    assert_eq!(
        image::image_dimensions(thumb["path"].as_str().unwrap()).unwrap(),
        (96, 48)
    );
    assert_eq!(
        run(&["screenshot", "--max-edge", "0"])["error"],
        "invalid_limit"
    );
    assert_eq!(
        run(&["screenshot", "--output", "bad"])["error"],
        "unknown_output"
    );
}
