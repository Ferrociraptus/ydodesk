use crate::{DesktopBackend, Result, accessibility, display, input, wm};
use input::{InputRequest, PointerCommand, Step};
use rmcp::schemars::{self, JsonSchema};
use serde::Deserialize;

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum Coord {
    Px(i32),
    Percent(String),
}
impl std::str::FromStr for Coord {
    type Err = &'static str;
    fn from_str(s: &str) -> Result<Self> {
        Ok(s.parse()
            .map(Self::Px)
            .unwrap_or_else(|_| Self::Percent(s.into())))
    }
}
impl Coord {
    pub fn integer(&self) -> Result<i32> {
        match self {
            Self::Px(n) => Ok(*n),
            _ => Err("invalid_coordinate"),
        }
    }
    fn local(&self, len: i32) -> Result<i32> {
        let v = match self {
            Self::Px(n) => *n,
            Self::Percent(raw) => {
                let pct = raw
                    .strip_suffix('%')
                    .and_then(|v| v.parse::<f64>().ok())
                    .filter(|p| (0.0..=100.0).contains(p))
                    .ok_or("invalid_coordinate")?;
                ((len as f64 * pct / 100.).floor() as i32).min(len - 1)
            }
        };
        (0..len).contains(&v).then_some(v).ok_or("outside_target")
    }
}

#[derive(Debug, Clone, Copy, clap::ValueEnum, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
enum Kind {
    Path,
    Bezier,
    Arc,
    Ellipse,
}
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(transparent)]
struct Points(Vec<[i32; 2]>);
fn points(raw: &str) -> Result<Points> {
    serde_json::from_str(raw).map_err(|_| "invalid_points")
}
fn pair(raw: &str) -> Result<Vec<i32>> {
    raw.split(',')
        .map(|s| s.parse().map_err(|_| "invalid_coordinate"))
        .collect()
}
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(transparent)]
struct Paths(Vec<Path>);
fn parse_paths(raw: &str) -> Result<Paths> {
    serde_json::from_str(raw).map_err(|_| "invalid_path")
}

#[derive(Debug, clap::Args, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Strokes {
    #[arg(value_parser=parse_paths)]
    paths: Paths,
    #[arg(long)]
    space: Option<String>,
    #[arg(long)]
    button: Option<String>,
    #[arg(long)]
    duration_ms: Option<u64>,
    #[arg(long)]
    segments: Option<usize>,
}
struct Prepared {
    start: [i32; 2],
    end: [i32; 2],
    sequence: input::Sequence,
}
#[derive(serde::Serialize)]
pub struct StrokeReceipt {
    executed: usize,
    verified: bool,
    end: [i32; 2],
}

#[derive(Debug, Clone, clap::Args, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Path {
    kind: Kind,
    #[arg(long,value_parser=points)]
    points: Option<Points>,
    /// X,Y in logical units.
    #[arg(long, allow_hyphen_values = true)]
    center: Option<String>,
    /// Radius or horizontal,vertical radii.
    #[arg(long)]
    radius: Option<String>,
    #[arg(long, allow_negative_numbers = true)]
    from: Option<f64>,
    #[arg(long, allow_negative_numbers = true)]
    to: Option<f64>,
    #[arg(long)]
    button: Option<String>,
    /// Total duration, 0 to 4800 milliseconds.
    #[arg(long)]
    duration_ms: Option<u64>,
    /// Number of segments, 2 to 60.
    #[arg(long)]
    segments: Option<usize>,
    /// desktop, output:NAME, window:ID, element:ID, client (automatic) or client:SCALE,DX,DY.
    #[arg(long)]
    space: Option<String>,
}
impl Path {
    fn samples(&self) -> Result<Vec<[i32; 2]>> {
        let n = self.segments.unwrap_or(48);
        if !(2..=60).contains(&n) {
            return Err("invalid_segments");
        }
        if self.duration_ms.unwrap_or(600) > 4800 {
            return Err("invalid_duration");
        }
        let bad = "invalid_path";
        let mut out = Vec::new();
        match self.kind {
            Kind::Path | Kind::Bezier => {
                let pts = &self.points.as_ref().ok_or(bad)?.0;
                if !(2..=61).contains(&pts.len())
                    || self.center.is_some()
                    || self.radius.is_some()
                    || self.from.is_some()
                    || self.to.is_some()
                {
                    return Err(bad);
                }
                if matches!(self.kind, Kind::Path) {
                    return Ok(pts.clone());
                }
                let [a, b, c, d] = pts.as_slice() else {
                    return Err(bad);
                };
                for i in 0..=n {
                    let t = i as f64 / n as f64;
                    let s = 1. - t;
                    out.push([0, 1].map(|j| {
                        (s * s * s * a[j] as f64
                            + 3. * s * s * t * b[j] as f64
                            + 3. * s * t * t * c[j] as f64
                            + t * t * t * d[j] as f64)
                            .round() as i32
                    }));
                }
            }
            Kind::Ellipse | Kind::Arc => {
                if self.points.is_some() {
                    return Err(bad);
                }
                let center = pair(self.center.as_deref().ok_or(bad)?)?;
                let [x, y] = center[..] else { return Err(bad) };
                let radii = pair(self.radius.as_deref().ok_or(bad)?)?;
                let (rx, ry) = match radii[..] {
                    [r] => (r, r),
                    [a, b] => (a, b),
                    _ => return Err(bad),
                };
                let (from, to) = match (self.kind, self.from, self.to) {
                    (Kind::Arc, Some(a), Some(b))
                        if a.is_finite() && b.is_finite() && a != b && (a - b).abs() <= 360. =>
                    {
                        (a, b)
                    }
                    (Kind::Ellipse, None, None) => (0., 360.),
                    _ => return Err(bad),
                };
                if rx <= 0 || ry <= 0 {
                    return Err(bad);
                }
                for i in 0..=n {
                    let t = (from + (to - from) * i as f64 / n as f64).to_radians();
                    out.push([
                        x.checked_add((rx as f64 * t.cos()).round() as i32)
                            .ok_or(bad)?,
                        y.checked_add((ry as f64 * t.sin()).round() as i32)
                            .ok_or(bad)?,
                    ]);
                }
            }
        }
        Ok(out)
    }
}

fn rect(v: Option<wm::Rectangle>) -> Result<[i32; 4]> {
    let r = v.ok_or("layout_unavailable")?;
    let mut nums = [0; 4];
    for (n, item) in nums.iter_mut().zip([r.x, r.y, r.width, r.height]) {
        *n = item.try_into().map_err(|_| "layout_unavailable")?;
    }
    Ok(nums)
}
fn calibrate(raw: &str, points: &mut [[i32; 2]]) -> Result<()> {
    let mut fields = raw.split(',');
    let mut next = || {
        fields
            .next()
            .and_then(|v| v.parse::<f64>().ok())
            .filter(|v| v.is_finite())
            .ok_or("invalid_space")
    };
    let scale = next()?;
    let offset = [next()?, next()?];
    if scale <= 0.0 || fields.next().is_some() {
        return Err("invalid_space");
    }
    for point in points {
        for (axis, delta) in point.iter_mut().zip(offset) {
            let value = (f64::from(*axis) * scale + delta).round();
            if !(i32::MIN as f64..=i32::MAX as f64).contains(&value) {
                return Err("invalid_coordinate");
            }
            *axis = value as i32;
        }
    }
    Ok(())
}

#[derive(serde::Serialize)]
pub struct ClientMap {
    #[serde(skip)]
    pub(crate) root: atspi::ObjectRefOwned,
    window: String,
    size: [i32; 2],
    offset: [i32; 2],
    scale: [f64; 2],
}

impl ClientMap {
    pub fn region(&self, [x, y, w, h]: [i32; 4]) -> Result<[i32; 4]> {
        let mut edges = [0; 4];
        for (i, (start, length)) in [(x, w), (y, h)].into_iter().enumerate() {
            let end = start.checked_add(length).ok_or("outside_target")?;
            if start < 0 || end > self.size[i] {
                return Err("outside_target");
            }
            let left = (f64::from(start) * self.scale[i]).ceil() as i32;
            let right = (f64::from(end) * self.scale[i]).floor() as i32;
            if right <= left {
                return Err("outside_target");
            }
            edges[i] = self.offset[i].checked_add(left).ok_or("outside_target")?;
            edges[i + 2] = right - left;
        }
        Ok(edges)
    }
    fn project(&self, x: Coord, y: Coord) -> Result<[i32; 2]> {
        let mut result = self.offset;
        for (i, c) in [x, y].iter().enumerate() {
            let local = c.local(self.size[i])?;
            let distance = (f64::from(local) * self.scale[i]).round() as i32;
            let last = (f64::from(self.size[i]) * self.scale[i]).round() as i32 - 1;
            result[i] = result[i]
                .checked_add(distance.min(last))
                .ok_or("invalid_coordinate")?;
        }
        Ok(result)
    }
}

impl DesktopBackend {
    pub async fn client_map(&self) -> Result<ClientMap> {
        input::check_unlocked().await?;
        let before = crate::agent::active().await?;
        let bad = "layout_unavailable";
        let window = before.id.clone();
        let pid = before.pid.ok_or(bad)?;
        let [x, y, w, h] = rect(before.client_geometry)?;
        let ([a, b], root) = accessibility::client_size(self.access().await?, pid).await?;
        let scale = [f64::from(w) / f64::from(a), f64::from(h) / f64::from(b)];
        if w <= 0 || h <= 0 || (scale[0] - scale[1]).abs() * f64::from(a.min(b)) > 2.0 {
            return Err(bad);
        }
        let after = crate::agent::active().await?;
        if before.id != after.id
            || before.pid != after.pid
            || before.client_geometry != after.client_geometry
        {
            return Err("target_lost");
        }
        Ok(ClientMap {
            root,
            window,
            size: [a, b],
            offset: [x, y],
            scale,
        })
    }
    async fn space(&self, space: &str) -> Result<[i32; 4]> {
        let bad = "layout_unavailable";
        let (kind, key) = space.split_once(':').ok_or("invalid_space")?;
        let area = match kind {
            "window" => {
                let id = self.agent.resolve(key).await?;
                let screens = wm::inventory().await?;
                let mut hits = screens.iter().filter(|w| w.id == id);
                let result = rect(hits.next().ok_or(bad)?.geometry)?;
                if hits.next().is_some() {
                    return Err("ambiguous_window");
                }
                result
            }
            "output" => {
                let list = tokio::task::spawn_blocking(display::outputs)
                    .await
                    .map_err(|_| bad)??;
                let mut hits = list
                    .outputs
                    .iter()
                    .filter(|m| m.name.as_deref() == Some(key));
                let first = hits.next().ok_or(bad)?;
                if hits.next().is_some() {
                    return Err("ambiguous_output");
                }
                let [x, y] = first.logical_position.ok_or(bad)?;
                let [w, h] = first.logical_size.ok_or(bad)?;
                [x, y, w, h]
            }
            "element" => {
                input::check_unlocked().await?;
                accessibility::screen_rect(self.access().await?, &self.agent.resolve(key).await?)
                    .await?
            }
            _ => return Err("invalid_space"),
        };
        if area[2] <= 0 || area[3] <= 0 || area[0] == i32::MIN || area[1] == i32::MIN {
            return Err(bad);
        }
        Ok(area)
    }
    pub async fn map_motion(&self, m: &mut input::Motion) -> Result<()> {
        if let Some(space) = m.space.take() {
            m.absolute = true;
            if space == "client" {
                let map = self.client_map().await?;
                [m.dx, m.dy] = map.project(m.dx.clone(), m.dy.clone())?.map(Coord::Px);
            } else if let Some(raw) = space.strip_prefix("client:") {
                let mut point = [m.dx.integer()?, m.dy.integer()?];
                calibrate(raw, std::slice::from_mut(&mut point))?;
                [m.dx, m.dy] = point.map(Coord::Px);
            } else if space != "desktop" {
                let [x, y, w, h] = self.space(&space).await?;
                m.dx = Coord::Px(x.checked_add(m.dx.local(w)?).ok_or("invalid_coordinate")?);
                m.dy = Coord::Px(y.checked_add(m.dy.local(h)?).ok_or("invalid_coordinate")?);
            }
        }
        Ok(())
    }
    pub async fn trace(
        &self,
        p: Path,
        slot: &mut Option<input::Session>,
    ) -> Result<input::InputReceipt> {
        let prepared = self.prepare_path(p).await?;
        Self::draw(prepared, slot).await
    }
    pub async fn strokes(
        &self,
        q: Strokes,
        slot: &mut Option<input::Session>,
    ) -> Result<StrokeReceipt> {
        let count = q.paths.0.len();
        if !(1..=12).contains(&count) {
            return Err("invalid_count");
        }
        let mut paths = Vec::with_capacity(count);
        for mut p in q.paths.0 {
            p.space = p.space.or_else(|| q.space.clone());
            p.duration_ms = p.duration_ms.or(q.duration_ms);
            p.segments = p.segments.or(q.segments);
            p.button = Some(
                p.button
                    .or_else(|| q.button.clone())
                    .unwrap_or_else(|| "left".into()),
            );
            paths.push(self.prepare_path(p).await?);
        }
        let mut receipt = StrokeReceipt {
            executed: 0,
            verified: true,
            end: paths[count - 1].end,
        };
        for path in paths {
            let end = path.end;
            crate::recovery::stroke(receipt.executed, None);
            let reply = Self::draw(path, slot).await?;
            receipt.verified &= reply.verified == Some(true);
            receipt.executed += 1;
            if reply.verified == Some(true) {
                crate::recovery::stroke(receipt.executed, Some(end));
            }
        }
        Ok(receipt)
    }
    async fn prepare_path(&self, p: Path) -> Result<Prepared> {
        let mut points = p.samples()?;
        let space = p.space.as_deref().unwrap_or("desktop");
        if space == "client" {
            let map = self.client_map().await?;
            for pt in &mut points {
                *pt = map.project(Coord::Px(pt[0]), Coord::Px(pt[1]))?;
            }
        } else if let Some(raw) = space.strip_prefix("client:") {
            calibrate(raw, &mut points)?;
        } else if space != "desktop" {
            let [x, y, w, h] = self.space(space).await?;
            for pt in &mut points {
                pt[0] = x
                    .checked_add(Coord::Px(pt[0]).local(w)?)
                    .ok_or("invalid_coordinate")?;
                pt[1] = y
                    .checked_add(Coord::Px(pt[1]).local(h)?)
                    .ok_or("invalid_coordinate")?;
            }
        }
        let n = (points.len() - 1) as u64;
        let duration = p.duration_ms.unwrap_or(600);
        let mut steps = vec![Step::Wait(40)];
        if let Some(b) = &p.button {
            if !matches!(b.as_str(), "left" | "right" | "middle") {
                return Err("invalid_button");
            }
            steps.push(Step::ButtonDown(b.clone()));
        }
        for (i, pair) in points.windows(2).enumerate() {
            let i = i as u64;
            let delta = [0, 1].map(|j| pair[1][j].saturating_sub(pair[0][j]));
            if delta.iter().any(|d| d.unsigned_abs() > 8_000_000) {
                return Err("invalid_motion");
            }
            steps.push(Step::Wait(duration * (i + 1) / n - duration * i / n));
            steps.push(Step::Move(delta));
        }
        if let Some(b) = &p.button {
            steps.push(Step::ButtonUp(b.clone()));
        }
        let sequence = input::Sequence(steps);
        input::validate(InputRequest::Gesture {
            sequence: sequence.clone(),
        })?;
        Ok(Prepared {
            start: points[0],
            end: *points.last().ok_or("invalid_path")?,
            sequence,
        })
    }
    async fn draw(
        prepared: Prepared,
        slot: &mut Option<input::Session>,
    ) -> Result<input::InputReceipt> {
        let Prepared {
            start: [x, y],
            end: [a, b],
            sequence,
        } = prepared;
        let first = input::send(
            slot,
            InputRequest::Pointer(PointerCommand::Move(input::Motion {
                dx: Coord::Px(x),
                dy: Coord::Px(y),
                absolute: true,
                space: None,
                duration_ms: None,
            })),
        )
        .await?;
        input::send(slot, InputRequest::Gesture { sequence }).await?;
        let verified = first.verified == Some(true);
        if verified && input::cursor().await.ok() != Some((a, b)) {
            return Err("outcome_unknown");
        }
        Ok(input::InputReceipt {
            sent: true,
            verified: Some(verified),
            backend: None,
            end: Some([a, b]),
        })
    }
}
