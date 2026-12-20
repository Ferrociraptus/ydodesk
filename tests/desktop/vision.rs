use super::{
    Bus,
    input::{Cursor, Portal},
    json, screen,
};
use base64::{Engine, engine::general_purpose::STANDARD};
use image::{Rgb, RgbImage};
use std::collections::HashMap;
use zbus::{
    Connection,
    message::Header,
    zvariant::{OwnedObjectPath, OwnedValue, Value},
};

pub(super) struct Capture(pub(super) String);

#[zbus::interface(name = "org.freedesktop.portal.Screenshot")]
impl Capture {
    #[zbus(property, name = "version")]
    fn version(&self) -> u32 {
        3
    }
    async fn screenshot(
        &self,
        parent: &str,
        options: HashMap<String, OwnedValue>,
        #[zbus(connection)] bus: &Connection,
        #[zbus(header)] header: Header<'_>,
    ) -> OwnedObjectPath {
        assert!(parent.is_empty());
        assert!(bool::try_from(&options["interactive"]).unwrap());
        Portal::default()
            .respond(
                bus,
                header,
                options,
                HashMap::from([("uri", Value::from(self.0.as_str()))]),
            )
            .await
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn images_are_explicit_and_never_blindly_moved_to() {
    let bus = Bus::new();
    let dir = tempfile::tempdir().unwrap();
    let frame = dir.path().join("test frame.png");
    let file = frame.to_str().unwrap();
    let path = dir.path().join("template.png");
    let template = path.to_str().unwrap();
    let mut image = RgbImage::new(32, 12);
    let tile = RgbImage::from_fn(2, 2, |x, y| Rgb([255, 30 * x as u8, 30 * y as u8]));
    tile.save(template).unwrap();
    image::imageops::replace(&mut image, &tile, 19, 1);
    image::imageops::replace(&mut image, &tile, 8, 7);
    image.save(file).unwrap();
    assert_eq!(
        bus.run(&["analyze", file, "--compare", template])["error"],
        "size_mismatch"
    );
    let blank = dir.path().join("blank.png");
    RgbImage::new(32, 12).save(&blank).unwrap();
    let delta = bus.run(&[
        "analyze",
        file,
        "--compare",
        blank.to_str().unwrap(),
        "--region",
        "15,0,10,6",
    ]);
    assert_eq!(delta["changed"], 4);
    assert_eq!(delta["bounds"], json!([19, 1, 2, 2]));
    let locate = |args: &[&str]| {
        let mut list = vec!["locate", template, "--source", file];
        list.extend_from_slice(args);
        bus.run(&list)
    };
    let hits = locate(&[]);
    assert_eq!(hits["matches"][0]["center"], json!([20, 2]), "{hits}");
    assert_eq!(hits["matches"][1]["score"], 1.0);
    let mut almost = tile.clone();
    almost.get_pixel_mut(0, 0)[0] -= 1;
    image::imageops::replace(&mut image, &almost, 2, 1);
    image.save(file).unwrap();
    let approximate = locate(&["--threshold", "0.99"]);
    assert_eq!(approximate["matches"][2]["x"], 2);
    assert!(approximate["matches"][2]["score"].as_f64().unwrap() < 1.0);
    assert_eq!(
        locate(&["--threshold", "0.99", "--limit", "1"])["matches"][0]["score"],
        1.0
    );
    let solid = dir.path().join("black.png");
    RgbImage::new(1, 1).save(&solid).unwrap();
    assert_eq!(
        bus.run(&[
            "locate",
            solid.to_str().unwrap(),
            "--source",
            file,
            "--limit",
            "1"
        ])["truncated"],
        true
    );
    assert_eq!(locate(&["--limit", "1"])["truncated"], true);
    assert_eq!(
        locate(&["--region", "8,7,2,2", "--threshold", "0.99"])["matches"][0]["x"],
        8
    );
    assert_eq!(
        locate(&["--region", "0,0,1,1", "--timeout-ms", "5"])["matches"],
        json!([])
    );
    let bytes = STANDARD.encode(std::fs::read(template).unwrap());
    let data = format!("data:image/png;base64,{bytes}");
    let rows = bus.pipe(
        &["batch", "--control"],
        &format!(
            "{}\n{}\n{}",
            json!({"cmd":"template","name":"icon","path":data}),
            json!({"cmd":"locate","template":"@icon","source":file}),
            json!({"cmd":"locate","template":"@missing","source":file})
        ),
    );
    assert_eq!(rows[0]["width"], 2, "{rows:?}");
    assert_eq!(rows[1], hits);
    assert_eq!(rows[2]["error"], "unknown_template");
    let commands = (0..9)
        .map(|i| json!({"cmd":"template","name":i.to_string(),"path":template}).to_string())
        .collect::<Vec<_>>()
        .join("\n");
    assert_eq!(
        bus.pipe(&["batch", "--control"], &commands)[8]["error"],
        "template_limit"
    );
    for (args, code) in [
        (vec!["--move-to"], "invalid_mapping"),
        (vec!["--limit", "0"], "invalid_search"),
        (vec!["--screen"], "invalid_search"),
        (vec!["--region", "1,0,50,5"], "invalid_region"),
        (vec!["--region", "bad"], "invalid_region"),
        (vec!["--threshold", "2"], "invalid_search"),
        (
            vec![
                "--move-to",
                "--scale",
                "1",
                "--origin-x",
                "0",
                "--origin-y",
                "0",
                "--limit",
                "1",
            ],
            "unique_match_required",
        ),
    ] {
        assert_eq!(locate(&args)["error"], code);
    }
    assert_eq!(
        bus.run(&["template", "bad/name", template])["error"],
        "invalid_name"
    );
    assert_eq!(
        bus.run(&["template", "icon", "data:image/png;base64,QQ=="])["error"],
        "invalid_image"
    );
    assert_eq!(
        bus.run(&["template", "icon", "/dev/null"])["error"],
        "invalid_image"
    );
    assert_eq!(
        bus.run(&["template", "icon", "/does/not/exist"])["error"],
        "image_unavailable"
    );
    assert_eq!(bus.run(&["screenshot"])["error"], "lock_state_unknown");
    let conn = bus.connect().await;
    screen(&conn, false).await;
    conn.request_name("org.freedesktop.portal.Desktop")
        .await
        .unwrap();
    let service = "/org/freedesktop/portal/desktop";
    conn.object_server()
        .at(service, Capture("file://remote.invalid/path".into()))
        .await
        .unwrap();
    assert_eq!(bus.run(&["screenshot"])["error"], "unsupported_uri");
    conn.object_server()
        .remove::<Capture, _>(service)
        .await
        .unwrap();
    conn.object_server()
        .at(
            service,
            Capture(format!("file://{}", file.replace(' ', "%20"))),
        )
        .await
        .unwrap();
    assert_eq!(bus.run(&["screenshot"])["path"], file);
    assert_eq!(bus.run(&["status"])["portal_versions"]["screenshot"], 3);
    let repeated = bus.run(&[
        "locate",
        template,
        "--screen",
        "--region",
        "0,0,1,1",
        "--captures",
        "2",
    ]);
    assert_eq!(repeated["paths"], json!([file, file]));
    assert_eq!(
        bus.run(&["locate", template, "--screen", "--captures", "0"])["error"],
        "invalid_search"
    );
    assert_eq!(
        bus.run(&["locate", template, "--screen"])["matches"],
        hits["matches"]
    );
    conn.object_server()
        .at(service, Portal::default())
        .await
        .unwrap();
    conn.request_name("org.gnome.Shell").await.unwrap();
    conn.object_server()
        .at("/org/ydodesk/Windows", Cursor)
        .await
        .unwrap();
    let moved = locate(&[
        "--region",
        "19,1,2,2",
        "--move-to",
        "--scale",
        "2",
        "--origin-x",
        "10",
        "--origin-y",
        "1",
    ]);
    assert_eq!(moved["motion"]["verified"], true, "{moved}");
}
