//! Map a verified AT-SPI rectangle to one visible output before requesting pixels.
use crate::{DesktopBackend, Result, accessibility, capture, display, input, vision};
use serde_json::{Value, json};

#[derive(PartialEq)]
struct Area {
    root: atspi::ObjectRefOwned,
    output: Value,
    region: [i64; 4],
}

fn select(list: &Value, [x, y, w, h]: [i32; 4], portal: bool) -> Result<(Value, [i64; 4])> {
    let bad = "layout_unavailable";
    let outputs = list["outputs"].as_array().ok_or(bad)?;
    if portal && outputs.len() != 1 {
        return Err("ambiguous_output");
    }
    let mut hit = None;
    for output in outputs {
        let [a, b]: [i32; 2] =
            serde_json::from_value(output["logical_position"].clone()).map_err(|_| bad)?;
        let [width, height]: [i32; 2] =
            serde_json::from_value(output["logical_size"].clone()).map_err(|_| bad)?;
        let (u, v) = (i64::from(x) - i64::from(a), i64::from(y) - i64::from(b));
        if u >= 0
            && v >= 0
            && u + i64::from(w) <= i64::from(width)
            && v + i64::from(h) <= i64::from(height)
        {
            if hit.is_some() {
                return Err("ambiguous_output");
            }
            hit = Some((output.clone(), [u, v, i64::from(w), i64::from(h)]));
        }
    }
    hit.ok_or("outside_target")
}

impl DesktopBackend {
    async fn area(&self, id: &str, portal: bool) -> Result<Area> {
        let map = self.client_map().await?;
        let local = accessibility::element_rect(self.access().await?, id, &map.root).await?;
        let bounds = map.region(local)?;
        let list = tokio::task::spawn_blocking(display::outputs)
            .await
            .map_err(|_| "wayland_failed")??;
        let (output, region) = select(&list, bounds, portal)?;
        Ok(Area {
            root: map.root,
            output,
            region,
        })
    }

    pub async fn element_shot(&self, id: &str, allow_full: bool) -> Result<Value> {
        let portal = !capture::native()?;
        if portal && !allow_full {
            return Err("full_screen_consent_required");
        }
        let area = self.area(id, portal).await?;
        let [x, y, w, h] = area.region;
        let mut source = None;
        let pixels = if portal {
            let path = input::screenshot().await?;
            source = Some(path.clone());
            let layout = area.output.clone();
            tokio::task::spawn_blocking(move || {
                let img = vision::decode(&path, 8192)?;
                let (pw, ph) = img.dimensions();
                let size = json!([pw, ph]);
                if size != layout["logical_size"] && size != layout["pixels"] {
                    return Err("layout_unavailable");
                }
                let [lw, lh]: [i64; 2] = serde_json::from_value(layout["logical_size"].clone())
                    .map_err(|_| "layout_unavailable")?;
                let edges = |pos: i64, len: i64, px: u32, logical: i64| {
                    let start = (pos * i64::from(px) + logical - 1) / logical;
                    let end = (pos + len) * i64::from(px) / logical;
                    (start as u32, (end - start).max(0) as u32)
                };
                let (a, c) = edges(x, w, pw, lw);
                let (b, d) = edges(y, h, ph, lh);
                if c == 0 || d == 0 {
                    return Err("outside_target");
                }
                Ok(image::imageops::crop_imm(&img, a, b, c, d).to_image())
            })
            .await
            .map_err(|_| "capture_failed")??
        } else {
            let name = area.output["name"].as_str().ok_or("layout_unavailable")?;
            capture::image(Some(name), Some(&format!("{x},{y},{w},{h}"))).await?
        };
        if self.area(id, portal).await? != area {
            return Err("target_lost");
        }
        let mut out = capture::persist(pixels).await?;
        out["region"] = json!(area.region);
        out["output"] = area.output["name"].clone();
        if let Some(path) = source {
            out["backend"] = json!("portal");
            out["source_path"] = json!(path);
        }
        Ok(out)
    }
}

#[test]
fn reject_seams_mirrors_and_multi_output_portal() {
    let output = json!({"logical_position":[-100,0],"logical_size":[100,80]});
    let list = json!({"outputs":[output,output]});
    assert_eq!(
        select(&list, [-50, 0, 20, 20], true),
        Err("ambiguous_output")
    );
    assert_eq!(
        select(&list, [-50, 0, 20, 20], false),
        Err("ambiguous_output")
    );
    assert_eq!(select(&list, [-5, 0, 20, 20], false), Err("outside_target"));
}
