//! Opt-in smoke test. Never inherit a display, a bus or an application profile.
use serde_json::Value;
use std::fs::Permissions;
use std::io::{BufRead, BufReader};
use std::os::unix::fs::PermissionsExt;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

struct Children(Vec<Child>);

impl Drop for Children {
    fn drop(&mut self) {
        for child in self.0.iter_mut().rev() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

fn wait_for(what: &str, mut ready: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(12);
    while !ready() {
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(100));
    }
}

#[test]
#[ignore = "requires KCalc, KWin, busctl, dbus-daemon and AT-SPI helpers"]
fn two_plus_three() {
    lab(false);
}

#[test]
fn kwin_eis() {
    if std::env::var_os("YDODESK_TEST_KWIN").is_some()
        || std::env::var_os("LLVM_PROFILE_FILE").is_some()
    {
        lab(true);
    }
}

fn lab(eis: bool) {
    let runtime = tempfile::Builder::new()
        .permissions(Permissions::from_mode(0o700))
        .tempdir()
        .unwrap();
    let isolated = |program: &str| {
        let mut cmd = Command::new(program);
        cmd.env_clear()
            .env("PATH", "/usr/bin:/bin")
            .env("HOME", runtime.path())
            .env("XDG_RUNTIME_DIR", runtime.path())
            .env("XDG_SESSION_TYPE", "wayland")
            .env("LC_ALL", "C.UTF-8")
            .env("QT_LINUX_ACCESSIBILITY_ALWAYS_ON", "1")
            .stdin(Stdio::null());
        cmd
    };
    let mut processes = Children(vec![
        isolated("dbus-daemon")
            .args(["--session", "--nofork", "--print-address=1"])
            .stdout(Stdio::piped())
            .spawn()
            .unwrap(),
    ]);
    let mut bus = String::new();
    BufReader::new(processes.0[0].stdout.take().unwrap())
        .read_line(&mut bus)
        .unwrap();
    assert!(bus.starts_with("unix:"));
    let private = |program: &str| {
        let mut cmd = isolated(program);
        cmd.env("DBUS_SESSION_BUS_ADDRESS", bus.trim());
        cmd
    };
    let mut start = |cmd: &mut Command| {
        let child = cmd.spawn().unwrap();
        let pid = child.id();
        processes.0.push(child);
        pid
    };
    let helper = |name: &str| {
        [
            "/usr/libexec",
            "/usr/lib/at-spi2-core",
            "/usr/lib/at-spi2",
            "/usr/bin",
        ]
        .iter()
        .map(|dir| format!("{dir}/{name}"))
        .find(|path| std::path::Path::new(path).is_file())
        .unwrap_or_else(|| panic!("missing AT-SPI helper {name}"))
    };
    start(private(&helper("at-spi-bus-launcher")).args(["--launch-immediately", "--a11y=1"]));
    wait_for("private accessibility bus", || {
        let output = private("busctl")
            .args([
                "--user",
                "call",
                "org.freedesktop.DBus",
                "/org/freedesktop/DBus",
                "org.freedesktop.DBus",
                "NameHasOwner",
                "s",
                "org.a11y.Bus",
            ])
            .output()
            .unwrap();
        output.stdout == b"b true\n"
    });
    start(&mut private(&helper("at-spi2-registryd")));
    let socket = "wayland-ydodesk";
    let entries = runtime.path().join(".local/share/applications");
    std::fs::create_dir_all(&entries).unwrap();
    let exe = std::fs::canonicalize(env!("CARGO_BIN_EXE_ydodesk")).unwrap();
    if eis {
        std::fs::write(
            entries.join("ydodesk.desktop"),
            include_str!("../bridges/kwin/ydodesk.desktop.in")
                .replace("@EXECUTABLE@", exe.to_str().unwrap()),
        )
        .unwrap();
    }
    start(private("kwin_wayland").args([
        "--virtual",
        "--no-global-shortcuts",
        "--no-kactivities",
        "--socket",
        socket,
    ]));
    wait_for("virtual compositor", || {
        runtime.path().join(socket).exists()
    });
    let desktop = |program: &str| {
        let mut cmd = private(program);
        if let Some(profile) = std::env::var_os("LLVM_PROFILE_FILE") {
            cmd.env("LLVM_PROFILE_FILE", profile);
        }
        cmd.env("WAYLAND_DISPLAY", socket)
            .env("QT_QPA_PLATFORM", "wayland");
        cmd
    };
    let app = start(&mut desktop("kcalc"));
    let pid = app.to_string();
    let run = |args: &[&str]| {
        let out = desktop(env!("CARGO_BIN_EXE_ydodesk"))
            .args(args)
            .output()
            .unwrap();
        let reply: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert!(out.status.success(), "{args:?} failed: {reply}");
        reply
    };
    wait_for("KCalc registration", || {
        run(&["apps"])["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|a| a["pid"] == app)
    });
    // The AT-SPI root can appear before the compositor maps the surface.
    let mut window = Value::Null;
    wait_for("KCalc window", || {
        let listed = run(&["toplevels"]);
        assert_eq!(listed["backend"], "kwin");
        let Some(row) = listed["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["pid"] == app)
        else {
            return false;
        };
        window = row.clone();
        true
    });
    assert!(window.get("title").is_none());
    let wid = window["id"].as_str().unwrap();
    assert_eq!(
        run(&["window-search", "--pid", &pid])["items"][0]["id"],
        wid
    );
    assert!(run(&["pointer"])["x"].is_number());
    // A mapped window can precede the virtual session's lock-state readiness.
    wait_for("unlocked virtual session", || {
        private("busctl")
            .args([
                "--user",
                "--auto-start=no",
                "call",
                "org.freedesktop.ScreenSaver",
                "/ScreenSaver",
                "org.freedesktop.ScreenSaver",
                "GetActive",
            ])
            .output()
            .unwrap()
            .stdout
            == b"b false\n"
    });
    // KWin 6.8.4's virtual renderer dereferences a missing EGL device in CaptureArea
    // on GPU-less runners. Keep the actual EIS and KCalc checks on those runners.
    if !std::path::Path::new("/dev/dri/renderD128").exists() {
        eprintln!(
            "No render node for virtual ScreenShot2. Testing its wire format on the private peer."
        );
    } else if eis {
        let shot = desktop(env!("CARGO_BIN_EXE_ydodesk"))
            .env("YDODESK_CAPTURE", "kwin")
            .args(["screenshot", "--region", "20,20,64,32"])
            .output()
            .unwrap();
        let result: Value = serde_json::from_slice(&shot.stdout).unwrap();
        assert_eq!(result["backend"], "kwin", "{result}");
        assert_eq!(result["width"], 64);
        assert_eq!(result["height"], 32);
        let full = desktop(env!("CARGO_BIN_EXE_ydodesk"))
            .env("YDODESK_CAPTURE", "kwin")
            .args([
                "observe",
                r#"[{"pixel":[20,20]},{"pixel":[21,21]}]"#,
                "--screen",
            ])
            .output()
            .unwrap();
        let result: Value = serde_json::from_slice(&full.stdout).unwrap();
        assert_eq!(result["readings"].as_array().unwrap().len(), 2);
    } else {
        // Some KWin versions accept clients without a desktop entry.
        let unregistered = desktop(env!("CARGO_BIN_EXE_ydodesk"))
            .env("YDODESK_CAPTURE", "kwin")
            .args(["screenshot", "--region", "20,20,64,32"])
            .output()
            .unwrap();
        let result: Value = serde_json::from_slice(&unregistered.stdout).unwrap();
        if unregistered.status.success() {
            assert_eq!(result["backend"], "kwin");
        } else {
            assert_eq!(result["error"], "permission_denied", "{result}");
        }
    }
    assert_eq!(
        run(&["window-geometry", wid, "--x", "10", "--y", "20"])["verified"],
        true
    );
    for mode in ["--add", "--remove"] {
        assert_eq!(run(&["window-state", wid, mode, "above"])["verified"], true);
    }
    if let Some(dir) = std::env::var_os("YDODESK_KDOTOOL_BIN_DIR") {
        let out = desktop(env!("CARGO_BIN_EXE_ydodesk"))
            .env("PATH", dir)
            .env("KDE_SESSION_VERSION", "6")
            .args(["kde-compat", "--", "getactivewindow", "getwindowpid"])
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
        assert_eq!(String::from_utf8(out.stdout).unwrap().trim(), pid);
    }
    for action in [
        "raise",
        "minimize",
        "restore",
        "focus",
        "maximize",
        "unmaximize",
        "fullscreen",
        "unfullscreen",
    ] {
        assert_eq!(run(&["window", wid, action])["verified"], true);
    }
    if run(&["workspaces"])["count"] == 1 {
        let added = private("busctl")
            .args([
                "--user",
                "call",
                "org.kde.KWin",
                "/VirtualDesktopManager",
                "org.kde.KWin.VirtualDesktopManager",
                "createDesktop",
                "us",
                "1",
                "Second",
            ])
            .status()
            .unwrap();
        assert!(added.success());
    }
    for number in ["2", "1"] {
        assert_eq!(
            run(&["window", wid, "move", "--workspace", number])["verified"],
            true
        );
        assert_eq!(
            run(&["workspace", number])["current"],
            number.parse::<u32>().unwrap()
        );
    }
    assert_eq!(run(&["window", wid, "focus"])["verified"], true);
    let field = run(&["find", &pid, "--role", "text", "--state", "editable"]);
    let fields = field["items"].as_array().unwrap();
    assert_eq!(fields.len(), 1);
    let id = fields[0]["id"].as_str().unwrap();
    assert_eq!(run(&["read", id])["text"], "");
    if eis {
        run(&["--set-input-backend", "kwin"]);
        assert_eq!(
            private("busctl")
                .args([
                    "--user",
                    "call",
                    "org.freedesktop.DBus",
                    "/org/freedesktop/DBus",
                    "org.freedesktop.DBus",
                    "NameHasOwner",
                    "s",
                    "org.freedesktop.portal.Desktop"
                ])
                .output()
                .unwrap()
                .stdout,
            b"b false\n"
        );
        assert_eq!(run(&["input-session", "both"])["backend"], "kwin");
        let out = desktop(env!("CARGO_BIN_EXE_ydodesk"))
            .args(["type", "1Тест"])
            .output()
            .unwrap();
        let rejected: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(rejected["error"], "unsupported_keymap");
        assert_eq!(run(&["read", id])["text"], "");
        run(&["key", "ctrl+v"]);
        assert_eq!(run(&["read", id])["text"], "");
        run(&["type", "84"]);
        assert_eq!(run(&["wait", id, "--text", "84"])["matched"], true);
        assert_eq!(
            run(&["keys", "plus 1 enter", "--id", id, "--text", "85"])["matched"],
            true
        );
        run(&["key", "esc"]);
        assert_eq!(run(&["wait", id, "--text", ""])["matched"], true);
        assert_eq!(
            run(&["move", "5", "5", "--absolute", "--duration-ms", "40"])["verified"],
            true
        );
        run(&["move", "1", "1"]);
        run(&["scroll", "1"]);
        run(&["click", "left"]);
        run(&["window", wid, "focus"]);
        run(&[
            "gesture",
            r#"[{"key":"2"},{"key":"plus"},{"key":"3"},{"key":"enter"}]"#,
        ]);
        assert_eq!(run(&["wait", id, "--text", "5"])["matched"], true);
        assert_eq!(run(&["read", id])["text"], "5");
        run(&["key", "esc"]);
        run(&["window", wid, "fullscreen"]);
        std::thread::sleep(Duration::from_millis(400));
        assert_eq!(run(&["read", id])["text"], "");
        let buttons = run(&[
            "find",
            &pid,
            "--role",
            "button",
            "--state",
            "showing",
            "--bounds",
            "--compact",
            "--limit",
            "50",
        ]);
        for (name, expected) in [
            ("Two", "2"),
            ("Add", "2+"),
            ("Three", "2+3"),
            ("Equals", "5"),
        ] {
            let item = buttons["items"]
                .as_array()
                .unwrap()
                .iter()
                .find(|row| row["name"] == name)
                .unwrap();
            let rect = &item["window_rect"];
            let center = |i: usize| {
                (rect[i].as_i64().unwrap() + rect[i + 2].as_i64().unwrap() / 2).to_string()
            };
            assert_eq!(
                run(&[
                    "click",
                    "left",
                    "--space",
                    "client",
                    "--x",
                    &center(0),
                    "--y",
                    &center(1)
                ])["verified"],
                true
            );
            assert_eq!(run(&["wait", id, "--text", expected])["matched"], true);
        }
        assert_eq!(run(&["read", id])["text"], "5");
        let full = run(&["ui", "--pid", &pid, "--all", "--limit", "200"]);
        let reduced = run(&[
            "ui",
            "--pid",
            &pid,
            "--all",
            "--editable",
            "--fields",
            "role,name",
            "--limit",
            "1",
        ]);
        assert_eq!(reduced["items"][0]["role"], "text");
        println!(
            "KCalc UI bytes {} -> {}",
            full.to_string().len(),
            reduced.to_string().len()
        );
        run(&["--set-input-backend", "portal"]);
        assert_eq!(
            std::fs::read_to_string(runtime.path().join(".config/ydodesk/input-backend")).unwrap(),
            "portal\n"
        );
        return;
    }
    let buttons = run(&[
        "find", &pid, "--role", "button", "--state", "showing", "--limit", "50",
    ]);
    assert_eq!(buttons["truncated"], false);
    for (name, expected) in [
        ("Two", "2"),
        ("Add", "2+"),
        ("Three", "2+3"),
        ("Equals", "5"),
    ] {
        let matches: Vec<_> = buttons["items"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|item| item["name"] == name)
            .collect();
        assert_eq!(matches.len(), 1, "{name}");
        let button = matches[0]["id"].as_str().unwrap();
        assert_eq!(run(&["act", button, "Press"])["accepted"], true);
        // Only retry observations. Repeating a press changes the expression.
        assert_eq!(run(&["wait", id, "--text", expected])["matched"], true);
        let result = run(&["read", id]);
        assert_eq!(result["text"], expected);
        assert_eq!(result["truncated"], false);
        println!("{name} -> {result}");
    }

    if std::env::var_os("YDODESK_MEASURE").is_some() {
        for args in [
            &["apps"][..],
            &[
                "find", &pid, "--role", "button", "--state", "showing", "--limit", "50",
            ],
            &["find", &pid, "--role", "text", "--state", "editable"],
            &["read", id],
            &["wait", id, "--text", "5"],
        ] {
            let mut micros = Vec::new();
            let mut bytes = 0;
            for _ in 0..21 {
                let before = Instant::now();
                let result = run(args);
                micros.push(before.elapsed().as_micros());
                bytes = result.to_string().len();
            }
            micros.sort_unstable();
            println!(
                "{args:?}: {} bytes, median {} us, p95 {} us",
                bytes, micros[10], micros[19]
            );
        }
    }
    assert_eq!(run(&["window", wid, "close"])["verified"], true);
}
