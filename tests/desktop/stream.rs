use super::{Bus, binary, input::Portal, screen};
use std::collections::HashMap;
use std::io::Write;
use zbus::{
    Connection,
    message::Header,
    zvariant::{ObjectPath, OwnedFd, OwnedObjectPath, OwnedValue, Value},
};

type Options = HashMap<String, OwnedValue>;
struct Stream(std::path::PathBuf);

#[zbus::interface(name = "org.freedesktop.portal.ScreenCast")]
impl Stream {
    async fn create_session(
        &self,
        options: Options,
        #[zbus(connection)] bus: &Connection,
        #[zbus(header)] header: Header<'_>,
    ) -> OwnedObjectPath {
        Portal::default()
            .respond(
                bus,
                header,
                options,
                HashMap::from([("session_handle", Value::from("/session"))]),
            )
            .await
    }
    async fn select_sources(
        &self,
        handle: ObjectPath<'_>,
        options: Options,
        #[zbus(connection)] bus: &Connection,
        #[zbus(header)] header: Header<'_>,
    ) -> OwnedObjectPath {
        assert_eq!(handle.as_str(), "/session");
        assert_eq!(u32::try_from(&options["types"]).unwrap(), 1);
        assert!(!bool::try_from(&options["multiple"]).unwrap());
        Portal::default()
            .respond(bus, header, options, HashMap::new())
            .await
    }
    async fn start(
        &self,
        _handle: ObjectPath<'_>,
        _parent: &str,
        options: Options,
        #[zbus(connection)] bus: &Connection,
        #[zbus(header)] header: Header<'_>,
    ) -> OwnedObjectPath {
        let streams = vec![(123u32, HashMap::<String, Value>::new())];
        tokio::time::sleep(std::time::Duration::from_millis(250)).await;
        Portal::default()
            .respond(
                bus,
                header,
                options,
                HashMap::from([("streams", Value::from(streams))]),
            )
            .await
    }
    #[zbus(name = "OpenPipeWireRemote")]
    fn open_remote(&self, _handle: ObjectPath<'_>, _options: Options) -> OwnedFd {
        OwnedFd::from(std::os::fd::OwnedFd::from(
            std::fs::File::open(&self.0).unwrap(),
        ))
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn stream_and_pixels() {
    let bus = Bus::new();
    assert_eq!(
        bus.run(&["stream", "open"])["error"],
        "batch_or_mcp_required"
    );
    let conn = bus.connect().await;
    screen(&conn, false).await;
    conn.request_name("org.freedesktop.portal.Desktop")
        .await
        .unwrap();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test.png");
    let mut image = image::RgbImage::new(4, 4);
    image.put_pixel(1, 1, image::Rgb([17, 34, 51]));
    image.save(&path).unwrap();
    let file = path.to_str().unwrap();
    let get = |args: &[&str]| bus.run(&[&["pixel", "1", "1", "--source", file][..], args].concat());
    let first = get(&["--size", "2"]);
    assert_eq!(first["hex"], "#112233");
    let old = first["fingerprint"].as_str().unwrap();
    let compare = ["--size", "2", "--compare", old];
    assert_eq!(get(&compare)["changed"], false);
    image.put_pixel(2, 2, image::Rgb([0, 22, 44]));
    image.save(&path).unwrap();
    assert_eq!(get(&compare)["changed"], true);
    let points = r#"[{"pixel":[1,1]},{"pixel":[2,2]}]"#;
    let colors = serde_json::json!([{"pixel":"#112233"},{"pixel":"#00162C"}]);
    assert_eq!(
        bus.run(&["observe", points, "--source", file])["readings"],
        colors
    );
    assert_eq!(bus.run(&["observe", points])["error"], "invalid_sample");
    assert_eq!(bus.run(&["observe", "[]"])["error"], "invalid_count");
    assert_eq!(
        bus.run(&["observe", r#"[{"pixel":[4,4]}]"#, "--source", file])["error"],
        "invalid_region"
    );
    assert_eq!(
        bus.pipe(
            &["batch"],
            r#"{"cmd":"observe","screen":true,"checks":[{"pixel":[0,0]}]}"#
        )[0]["error"],
        "read_only"
    );
    assert_eq!(get(&["--size", "4"])["error"], "invalid_region");
    assert_eq!(get(&["--screen"])["error"], "invalid_sample");
    assert_eq!(get(&["--output", "A"])["error"], "invalid_sample");
    assert_eq!(
        bus.run(&["pixel", "0", "0", "--screen"])["error"],
        "stream_required"
    );
    assert_eq!(
        bus.pipe(&["batch"], r#"{"cmd":"stream","operation":"open"}"#)[0]["error"],
        "read_only"
    );
    conn.object_server()
        .at("/org/freedesktop/portal/desktop", Stream(path.clone()))
        .await
        .unwrap();
    let tool = dir.path().join("gst-launch-1.0");
    let timed = bus.pipe(
        &[
            "batch",
            "--interactive",
            "--control",
            "--operation-ms",
            "100",
        ],
        r#"{"cmd":"stream","operation":"open"}
{"cmd":"stream","operation":"close"}"#,
    );
    assert_eq!(timed[0]["error"], "portal_timeout");
    assert_eq!(timed[1]["open"], false);
    assert!(
        std::process::Command::new("rustc")
            .args(["--edition=2024", "tests/fixtures/frame.rs", "-o"])
            .arg(tool)
            .status()
            .unwrap()
            .success()
    );
    let mut proc = binary()
        .env("DBUS_SESSION_BUS_ADDRESS", &bus.address)
        .env("XDG_RUNTIME_DIR", dir.path())
        .env("PATH", dir.path())
        .args(["batch", "--control"])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    proc.stdin
        .take()
        .unwrap()
        .write_all(
            br#"{"cmd":"stream","operation":"open"}
{"cmd":"pixel","x":1,"y":1,"screen":true}
{"cmd":"pixel","x":2,"y":2,"screen":true}
{"cmd":"stream","operation":"save"}
{"cmd":"observe","screen":true,"checks":[{"pixel":[1,1]},{"pixel":[2,2]}]}
{"cmd":"stream","operation":"close"}
"#,
        )
        .unwrap();
    let data = proc.wait_with_output().unwrap();
    let out = String::from_utf8(data.stdout).unwrap();
    assert!(data.status.success(), "{out}");
    let rows: Vec<serde_json::Value> = out
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(rows[1]["hex"], "#112233");
    assert_eq!(rows[2]["hex"], "#00162C");
    assert_eq!(rows[3]["backend"], "screencast");
    assert_eq!(rows[4]["readings"], colors);
    assert_eq!(rows[5]["open"], false);
}
