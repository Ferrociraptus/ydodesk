use crate::{Result, capture, input, vision};
use rmcp::schemars::{self, JsonSchema};
use serde::Deserialize;
#[derive(serde::Serialize)]
pub struct PixelSample {
    hex: String,
    rgb: [u8; 3],
    fingerprint: String,
    pixels: [u32; 2],
    #[serde(skip_serializing_if = "Option::is_none")]
    changed: Option<bool>,
}
use std::hash::{DefaultHasher, Hash, Hasher};

#[derive(Debug, clap::Args, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PixelSampleRequest {
    x: u32,
    y: u32,
    /// Image file or data URI. Coordinates are source pixels.
    #[arg(long)]
    pub source: Option<String>,
    /// Read an open ScreenCast stream or opt-in native Wayland or X11 region.
    #[arg(long)]
    #[serde(default)]
    pub screen: bool,
    #[arg(long)]
    output: Option<String>,
    /// Fingerprint a square of this side starting at X,Y (1..256).
    #[arg(long)]
    size: Option<u32>,
    /// Previous fingerprint for this source and rectangle.
    #[arg(long)]
    compare: Option<String>,
}

impl PixelSampleRequest {
    pub async fn run(self, stream: &input::stream::ScreenCastSession) -> Result<PixelSample> {
        let Self {
            x,
            y,
            source,
            screen,
            output,
            size,
            compare,
        } = self;
        let n = size.unwrap_or(1);
        if screen == source.is_some()
            || !(1..=256).contains(&n)
            || compare
                .as_ref()
                .is_some_and(|s| s.len() != 16 || !s.bytes().all(|b| b.is_ascii_hexdigit()))
        {
            return Err("invalid_sample");
        }
        let native = screen && capture::native()?;
        if !native && output.is_some() {
            return Err("invalid_sample");
        }
        let (image, u, v) = if let Some(path) = source {
            (
                tokio::task::spawn_blocking(move || vision::decode(&path, 8192))
                    .await
                    .map_err(|_| "invalid_image")??,
                x,
                y,
            )
        } else if native {
            // Native capture takes logical coordinates. A scaled region can have more pixels.
            let spec = format!("{x},{y},{n},{n}");
            (capture::image(output.as_deref(), Some(&spec)).await?, 0, 0)
        } else {
            (stream.frame().await?, x, y)
        };
        let (w, h) = if native { image.dimensions() } else { (n, n) };
        if u.saturating_add(w) > image.width() || v.saturating_add(h) > image.height() {
            return Err("invalid_region");
        }
        let [r, g, b] = image.get_pixel(u, v).0;
        let mut hash = DefaultHasher::new();
        (x, y, w, h).hash(&mut hash);
        for row in v..v + h {
            for col in u..u + w {
                image.get_pixel(col, row).0.hash(&mut hash);
            }
        }
        let fingerprint = format!("{:016x}", hash.finish());
        let changed = compare.map(|s| !fingerprint.eq_ignore_ascii_case(&s));
        Ok(PixelSample {
            hex: format!("#{r:02X}{g:02X}{b:02X}"),
            rgb: [r, g, b],
            fingerprint,
            pixels: [w, h],
            changed,
        })
    }
}
