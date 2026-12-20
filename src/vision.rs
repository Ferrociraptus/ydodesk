//! Optional, explicit image matching. No screen access from metadata queries.
use crate::{Result, input};
use base64::{Engine, engine::general_purpose::STANDARD};
use image::{ImageReader, RgbImage};
use rayon::prelude::*;
use rmcp::schemars::{self, JsonSchema};
use serde::Deserialize;
#[derive(serde::Serialize)]
pub struct Analysis {
    region: [u32; 4],
    mean_rgb: [u64; 3],
    #[serde(skip_serializing_if = "Option::is_none")]
    changed: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    bounds: Option<[u32; 4]>,
}
#[derive(serde::Serialize)]
pub struct TemplateInfo {
    name: String,
    width: u32,
    height: u32,
}
#[derive(serde::Serialize)]
struct TemplateMatch {
    x: u32,
    y: u32,
    center: [u32; 2],
    score: f64,
}
#[derive(serde::Serialize)]
pub struct Locations {
    width: u32,
    height: u32,
    matches: Vec<TemplateMatch>,
    truncated: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    paths: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    motion: Option<input::InputReceipt>,
}
use std::{
    collections::HashMap,
    io::{Cursor, Read},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

#[derive(Debug, clap::Args, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Locate {
    /// PNG/JPEG path, base64 image data URI or @name.
    template: String,
    /// Search this file or data URI. Choose exactly one of --source and --screen.
    #[arg(long)]
    source: Option<String>,
    /// Request a capture with the selected backend.
    #[arg(long)]
    #[serde(default)]
    screen: bool,
    /// Exact monitor name for native --screen searches.
    #[arg(long)]
    output: Option<String>,
    /// Maximum captures for --screen, stopping on a match (1 to 3).
    #[arg(long)]
    captures: Option<u8>,
    /// Restrict search to X,Y,WIDTH,HEIGHT in source pixels.
    #[arg(long)]
    region: Option<String>,
    /// Minimum RGB similarity, from 0 to 1. Default is exact.
    #[arg(long)]
    threshold: Option<f64>,
    /// Number of matches to return, 1 to 32. Default 8.
    #[arg(long)]
    limit: Option<usize>,
    /// Retry a changing source file for up to 5000 ms.
    #[arg(long)]
    timeout_ms: Option<u64>,
    /// Move to the center of a unique match. Supply scale and both origins.
    #[arg(long)]
    #[serde(default)]
    move_to: bool,
    #[arg(long)]
    scale: Option<f64>,
    #[arg(long, allow_negative_numbers = true)]
    origin_x: Option<i32>,
    #[arg(long, allow_negative_numbers = true)]
    origin_y: Option<i32>,
}

#[derive(Default)]
pub struct Templates(Mutex<HashMap<String, Arc<PreparedTemplate>>>);

struct PreparedTemplate {
    image: RgbImage,
    probe: (u32, u32),
}

impl PreparedTemplate {
    fn new(image: RgbImage) -> Self {
        // A contrasting detail rejects empty backgrounds cheaply. Every
        // surviving candidate still has to pass the full RGB comparison.
        let mut probe = (0, 0);
        let mut best = 0;
        if let Some(first) = image.pixels().next() {
            for (x, y, p) in image.enumerate_pixels() {
                let contrast = (0..3)
                    .map(|i| u16::from(p[i].abs_diff(first[i])))
                    .sum::<u16>();
                if contrast > best {
                    probe = (x, y);
                    best = contrast;
                }
            }
        }
        Self { image, probe }
    }
}

pub(crate) fn decode(path: &str, side: u32) -> Result<RgbImage> {
    const MAX: u64 = 32 * 1024 * 1024;
    let bytes = if let Some(raw) = path
        .strip_prefix("data:image/png;base64,")
        .or_else(|| path.strip_prefix("data:image/jpeg;base64,"))
    {
        if raw.len() > MAX as usize {
            return Err("image_too_large");
        }
        STANDARD.decode(raw).map_err(|_| "invalid_image")?
    } else {
        let meta = std::fs::metadata(path).map_err(|_| "image_unavailable")?;
        if !meta.is_file() || meta.len() > MAX {
            return Err("invalid_image");
        }
        let mut bytes = Vec::new();
        std::fs::File::open(path)
            .and_then(|f| f.take(MAX + 1).read_to_end(&mut bytes))
            .map_err(|_| "image_unavailable")?;
        if bytes.len() as u64 > MAX {
            return Err("image_too_large");
        }
        bytes
    };
    decode_bytes(bytes, side)
}

pub(crate) fn decode_bytes(bytes: Vec<u8>, side: u32) -> Result<RgbImage> {
    let mut reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|_| "invalid_image")?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(side);
    limits.max_image_height = Some(side);
    limits.max_alloc = Some(192 * 1024 * 1024);
    reader.limits(limits);
    Ok(reader.decode().map_err(|_| "invalid_image")?.into_rgb8())
}

pub(crate) fn region(spec: Option<&str>, w: u32, h: u32) -> Result<[u32; 4]> {
    let Some(s) = spec else {
        return Ok([0, 0, w, h]);
    };
    let [x, y, a, b]: [u32; 4] = s
        .split(',')
        .map(str::parse::<u32>)
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| "invalid_region")?
        .try_into()
        .map_err(|_| "invalid_region")?;
    if a == 0 || b == 0 || x.saturating_add(a) > w || y.saturating_add(b) > h {
        return Err("invalid_region");
    }
    Ok([x, y, a, b])
}

pub async fn analyze(
    source: String,
    compare: Option<String>,
    spec: Option<String>,
) -> Result<Analysis> {
    tokio::task::spawn_blocking(move || {
        let frame = decode(&source, 8192)?;
        let reference = compare.map(|p| decode(&p, 8192)).transpose()?;
        if reference
            .as_ref()
            .is_some_and(|r| r.dimensions() != frame.dimensions())
        {
            return Err("size_mismatch");
        }
        let [x, y, w, h] = region(spec.as_deref(), frame.width(), frame.height())?;
        let mut total = [0u64; 3];
        let mut count = 0;
        let (mut l, mut t, mut r, mut b) = (x + w, y + h, x, y);
        for j in y..y + h {
            for i in x..x + w {
                let p = frame.get_pixel(i, j);
                for (sum, c) in total.iter_mut().zip(p.0) {
                    *sum += u64::from(c);
                }
                if reference
                    .as_ref()
                    .is_some_and(|img| img.get_pixel(i, j) != p)
                {
                    count += 1;
                    l = l.min(i);
                    t = t.min(j);
                    r = r.max(i);
                    b = b.max(j);
                }
            }
        }
        Ok(Analysis {
            region: [x, y, w, h],
            mean_rgb: total.map(|n| n / u64::from(w * h)),
            changed: reference.map(|_| count),
            bounds: (count > 0).then(|| [l, t, r - l + 1, b - t + 1]),
        })
    })
    .await
    .map_err(|_| "invalid_image")?
}

type Hit = (u64, u32, u32);

#[cfg(test)]
mod matching_tests;

fn scan(
    src: &RgbImage,
    prepared: &PreparedTemplate,
    area: [u32; 4],
    threshold: f64,
    limit: usize,
) -> Result<Vec<Hit>> {
    let pattern = &prepared.image;
    let [left, top, width, height] = area;
    let (w, h) = pattern.dimensions();
    if w == 0 || h == 0 || w > width || h > height {
        return Ok(Vec::new());
    }
    let stride = src.width() as usize * 3;
    let len = w as usize * 3;
    let (px, py) = prepared.probe;
    let offset = py as usize * stride + px as usize * 3;
    let probe = pattern.get_pixel(px, py).0;
    let max = ((1.0 - threshold) * pattern.as_raw().len() as f64 * 255.0 + 1e-8) as u64;
    let deadline = Instant::now() + Duration::from_secs(3);
    // Keep only the best limit + 1 in each row. The extra match prevents ambiguous moves.
    let rows = (top..=top + height - h)
        .into_par_iter()
        .map(|y| {
            let mut hits = Vec::new();
            let mut cutoff = max;
            'position: for x in left..=left + width - w {
                let start = y as usize * stride + x as usize * 3;
                if (x - left) % 256 == 0 && Instant::now() >= deadline {
                    return Err("search_budget_exceeded");
                }
                if cutoff == 0 && src.as_raw()[start + offset..start + offset + 3] != probe {
                    continue;
                }
                let mut error = 0;
                for (i, row) in pattern.as_raw().chunks_exact(len).enumerate() {
                    if i > 0 && i % 64 == 0 && Instant::now() >= deadline {
                        return Err("search_budget_exceeded");
                    }
                    let offset = start + i * stride;
                    let sample = &src.as_raw()[offset..offset + len];
                    if max == 0 {
                        if row != sample {
                            continue 'position;
                        }
                    } else {
                        for (a, b) in row.iter().zip(sample) {
                            error += u64::from(a.abs_diff(*b));
                            if error > cutoff {
                                continue 'position;
                            }
                        }
                    }
                }
                hits.push((error, y, x));
                if hits.len() > limit {
                    hits.sort_unstable();
                    hits.truncate(limit + 1);
                    cutoff = hits[limit].0;
                    if cutoff == 0 {
                        break;
                    }
                }
            }
            Ok(hits)
        })
        .collect::<Result<Vec<_>>>()?;
    let mut hits: Vec<_> = rows.into_iter().flatten().collect();
    hits.sort_unstable();
    hits.truncate(limit + 1);
    Ok(hits)
}

impl Templates {
    async fn load(&self, path: String) -> Result<Arc<PreparedTemplate>> {
        if let Some(name) = path.strip_prefix('@') {
            return self
                .0
                .lock()
                .map_err(|_| "unavailable")?
                .get(name)
                .cloned()
                .ok_or("unknown_template");
        }
        tokio::task::spawn_blocking(move || {
            decode(&path, 1024).map(PreparedTemplate::new).map(Arc::new)
        })
        .await
        .map_err(|_| "invalid_image")?
    }

    pub async fn store(&self, name: String, path: String) -> Result<TemplateInfo> {
        if name.is_empty()
            || name.len() > 64
            || !name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b))
        {
            return Err("invalid_name");
        }
        let image = self.load(path).await?;
        let mut map = self.0.lock().map_err(|_| "unavailable")?;
        if map.len() >= 8 && !map.contains_key(&name) {
            return Err("template_limit");
        }
        let reply = TemplateInfo {
            name: name.clone(),
            width: image.image.width(),
            height: image.image.height(),
        };
        map.insert(name, image);
        Ok(reply)
    }

    pub async fn locate(&self, q: Locate, slot: &mut Option<input::Session>) -> Result<Locations> {
        let limit = q.limit.unwrap_or(8);
        let threshold = q.threshold.unwrap_or(1.0);
        let ms = q.timeout_ms.unwrap_or(0);
        let captures = q.captures.unwrap_or(1);
        if q.source.is_some() == q.screen
            || ((q.captures.is_some() || q.output.is_some()) && !q.screen)
            || !(1..=3).contains(&captures)
            || !(1..=32).contains(&limit)
            || !(0.0..=1.0).contains(&threshold)
            || ms > 5000
            || (ms > 0 && (q.screen || q.source.as_ref().is_some_and(|s| s.starts_with("data:"))))
        {
            return Err("invalid_search");
        }
        let mapping = match (q.move_to, q.scale, q.origin_x, q.origin_y) {
            (true, Some(s), Some(x), Some(y)) if (0.1..=16.0).contains(&s) => Some((s, x, y)),
            (false, None, None, None) => None,
            _ => return Err("invalid_mapping"),
        };
        region(q.region.as_deref(), 8192, 8192)?;
        let pattern = self.load(q.template).await?;
        let mut paths = Vec::new();
        let native = q.screen && crate::capture::native()?;
        if !native && q.output.is_some() {
            return Err("native_capture_required");
        }
        enum Source {
            Frame(RgbImage),
            File(String),
        }
        let mut attempts = 0;
        let deadline = Instant::now() + Duration::from_millis(ms);
        let hits = loop {
            attempts += 1;
            let src = if native {
                Source::Frame(crate::capture::image(q.output.as_deref(), None).await?)
            } else if let Some(source) = &q.source {
                Source::File(source.clone())
            } else {
                let path = input::screenshot().await?;
                paths.push(path.clone());
                Source::File(path)
            };
            let (t, spec) = (pattern.clone(), q.region.clone());
            let found = tokio::task::spawn_blocking(move || {
                let image = match src {
                    Source::Frame(image) => image,
                    Source::File(path) => decode(&path, 8192)?,
                };
                let area = region(spec.as_deref(), image.width(), image.height())?;
                scan(&image, &t, area, threshold, limit)
            })
            .await
            .map_err(|_| "invalid_image")??;
            if !found.is_empty()
                || (q.screen && attempts >= usize::from(captures))
                || (!q.screen && Instant::now() >= deadline)
            {
                break found;
            }
            if q.screen {
                continue;
            }
            tokio::time::sleep(
                Duration::from_millis(100).min(deadline.saturating_duration_since(Instant::now())),
            )
            .await;
        };
        let pattern = &pattern.image;
        let (w, h) = pattern.dimensions();
        let matches = hits
            .iter()
            .take(limit)
            .map(|&(error, y, x)| {
                let score = 1.0 - error as f64 / (pattern.as_raw().len() as f64 * 255.0);
                TemplateMatch {
                    x,
                    y,
                    center: [x + w / 2, y + h / 2],
                    score,
                }
            })
            .collect::<Vec<_>>();
        let mut reply = Locations {
            width: w,
            height: h,
            matches,
            truncated: hits.len() > limit,
            paths: q.screen.then_some(paths),
            motion: None,
        };
        if let Some((scale, ox, oy)) = mapping {
            let &[(_, y, x)] = hits.as_slice() else {
                return Err("unique_match_required");
            };
            let pos =
                |n: u32, origin: i32| origin.saturating_add((n as f64 / scale).round() as i32);
            let motion = input::Motion {
                dx: crate::paths::Coord::Px(pos(x + w / 2, ox)),
                dy: crate::paths::Coord::Px(pos(y + h / 2, oy)),
                space: None,
                duration_ms: None,
                absolute: true,
            };
            reply.motion = Some(
                input::send(
                    slot,
                    input::InputRequest::Pointer(input::PointerCommand::Move(motion)),
                )
                .await?,
            );
        }
        Ok(reply)
    }
}
