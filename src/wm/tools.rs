use super::*;
use regex::RegexBuilder;
use std::collections::BTreeMap;
use std::time::Duration;

#[derive(Clone, Debug, PartialEq, clap::Args, serde::Deserialize, rmcp::schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
#[serde(deny_unknown_fields)]
pub struct Search {
    /// Return changed projected rows since the previous identical diff query in this session.
    #[arg(long)]
    #[serde(default)]
    pub(crate) diff: bool,
    /// Project output columns. Use ref for short session IDs and --titles for title.
    #[arg(long, value_delimiter = ',')]
    #[serde(default)]
    pub(crate) fields: Vec<crate::probes::Column>,
    pub pattern: Option<String>,
    #[arg(long)]
    pub(crate) id: Option<String>,
    #[arg(long)]
    pid: Option<u32>,
    #[arg(long)]
    workspace: Option<u32>,
    /// Match title, class, class_name, app_id or role. Repeat or separate with commas.
    #[arg(long, value_delimiter = ',')]
    #[serde(default)]
    field: Vec<String>,
    #[arg(long)]
    #[serde(default)]
    active: bool,
    #[arg(long)]
    #[serde(default)]
    pub(crate) titles: bool,
    #[arg(long)]
    #[serde(default)]
    case_sensitive: bool,
    /// Require every selected pattern field to match.
    #[arg(long)]
    #[serde(default)]
    all: bool,
    #[arg(long)]
    limit: Option<usize>,
}

#[derive(Clone, Debug, serde::Deserialize, rmcp::schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
#[serde(untagged)]
enum Coordinate {
    Pixels(i64),
    Specification(String),
}

impl std::str::FromStr for Coordinate {
    type Err = std::convert::Infallible;
    fn from_str(raw: &str) -> Result<Self, Self::Err> {
        Ok(Self::Specification(raw.into()))
    }
}

#[derive(Debug, clap::Args, serde::Deserialize, rmcp::schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
#[serde(deny_unknown_fields)]
pub struct Geometry {
    pub(crate) id: String,
    #[arg(long, allow_hyphen_values = true)]
    x: Option<Coordinate>,
    #[arg(long, allow_hyphen_values = true)]
    y: Option<Coordinate>,
    #[arg(long)]
    width: Option<Coordinate>,
    #[arg(long)]
    height: Option<Coordinate>,
    #[arg(long)]
    #[serde(default)]
    relative: bool,
}

#[derive(Debug, clap::Args, serde::Deserialize, rmcp::schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
#[serde(deny_unknown_fields)]
pub struct Properties {
    pub(crate) id: String,
    #[arg(long, value_delimiter = ',')]
    #[serde(default)]
    add: Vec<String>,
    #[arg(long, value_delimiter = ',')]
    #[serde(default)]
    remove: Vec<String>,
    #[arg(long, value_delimiter = ',')]
    #[serde(default)]
    toggle: Vec<String>,
}

fn coordinate(raw: &str, origin: i64, length: i64) -> Result<i64> {
    let value = if let Some(percent) = raw.strip_suffix('%') {
        let n = percent.parse::<f64>().map_err(|_| "invalid_geometry")?;
        if !n.is_finite() || length <= 0 || n.abs() > 1000.0 {
            return Err("invalid_geometry");
        }
        origin.saturating_add((n * length as f64 / 100.0).round() as i64)
    } else {
        raw.parse().map_err(|_| "invalid_geometry")?
    };
    Ok(value)
}

impl DesktopBackendDispatcher {
    pub(crate) async fn search(&self, query: Search) -> Result<WindowInventory> {
        let fields = ["title", "class", "class_name", "app_id", "role"];
        if query.field.iter().any(|f| !fields.contains(&f.as_str())) {
            return Err("invalid_field");
        }
        let limit = query.limit.unwrap_or(32);
        if !(1..=256).contains(&limit) {
            return Err("invalid_limit");
        }
        let re = query
            .pattern
            .as_ref()
            .map(|pattern| {
                RegexBuilder::new(pattern)
                    .size_limit(1024 * 1024)
                    .case_insensitive(!query.case_sensitive)
                    .build()
            })
            .transpose()
            .map_err(|_| "invalid_pattern")?;
        let mut list = self.inventory(query.titles || re.is_some()).await?;
        let rows = &mut list.items;
        rows.retain(|row| {
            let matches = |(_, s): (&str, &Option<String>)| {
                s.as_ref()
                    .is_some_and(|s| re.as_ref().is_some_and(|r| r.is_match(s)))
            };
            let mut selected = fields
                .into_iter()
                .zip([
                    &row.title,
                    &row.class,
                    &row.class_name,
                    &row.app_id,
                    &row.role,
                ])
                .filter(|(f, _)| query.field.is_empty() || query.field.iter().any(|i| i == f));
            query.id.as_ref().is_none_or(|id| row.id == *id)
                && query.pid.is_none_or(|n| row.pid == Some(n))
                && query.workspace.is_none_or(|n| {
                    row.workspace == Some(n.into())
                        || row.properties.get(&WindowProperty::AllWorkspaces) == Some(&true)
                })
                && (!query.active || row.active == Some(true))
                && (re.is_none()
                    || if query.all {
                        selected.all(matches)
                    } else {
                        selected.any(matches)
                    })
        });
        let more = rows.len() > limit;
        rows.truncate(limit);
        if !query.titles {
            for row in rows {
                row.title = None;
            }
        }
        list.truncated |= more;
        Ok(list)
    }

    pub(crate) async fn pointer(&self) -> Result<PointerPosition> {
        if !self.0.pointer_readback() {
            return Err("pointer_unavailable");
        }
        let Response::Pointer(mut data) = self.0.request(Request::Pointer).await? else {
            return Err("invalid_reply");
        };
        data.backend = self.name();
        if let Some(id) = &mut data.id {
            id.insert_str(0, &self.prefix());
        }
        Ok(data)
    }

    pub(crate) async fn place(&self, geometry: Geometry) -> Result<VerifiedWindowChange> {
        let before = self.inventory(false).await?;
        let row = lookup(&before, &geometry.id)?.ok_or("stale_id")?;
        let mut patch = BTreeMap::new();
        for (i, (key, spec)) in [
            (Axis::X, geometry.x),
            (Axis::Y, geometry.y),
            (Axis::Width, geometry.width),
            (Axis::Height, geometry.height),
        ]
        .into_iter()
        .enumerate()
        {
            let Some(raw) = spec else { continue };
            let old = row.geometry.ok_or("unsupported_action")?.coordinate(key);
            let length = row
                .screen
                .map_or(0, |s| if i % 2 == 0 { s.width } else { s.height });
            let origin = if i < 2 && !geometry.relative {
                row.screen.map_or(0, |s| s.coordinate(key))
            } else {
                0
            };
            let mut n = match raw {
                Coordinate::Pixels(n) => n,
                Coordinate::Specification(raw) => coordinate(&raw, origin, length)?,
            };
            if i < 2 && geometry.relative {
                n = n.saturating_add(old);
            }
            if !(-100000..=100000).contains(&n) || (i >= 2 && n <= 0) {
                return Err("invalid_geometry");
            }
            patch.insert(key, n);
        }
        if self.0.paired_geometry() {
            for (a, b) in [(Axis::X, Axis::Y), (Axis::Width, Axis::Height)] {
                if patch.contains_key(&a) || patch.contains_key(&b) {
                    for k in [a, b] {
                        patch
                            .entry(k)
                            .or_insert(row.geometry.ok_or("unsupported_action")?.coordinate(k));
                    }
                }
            }
        }
        self.patch(&geometry.id, WindowPatch::Geometry(patch)).await
    }

    pub(crate) async fn properties(&self, change: Properties) -> Result<VerifiedWindowChange> {
        let before = self.inventory(false).await?;
        let row = lookup(&before, &change.id)?.ok_or("stale_id")?;
        let mut patch = BTreeMap::new();
        for (names, desired) in [
            (change.add, Some(true)),
            (change.remove, Some(false)),
            (change.toggle, None),
        ] {
            for key in names {
                use clap::ValueEnum;
                let key = WindowProperty::from_str(&key.replace('-', "_"), true)
                    .map_err(|_| "unsupported_action")?;
                let old = row.properties.get(&key).ok_or("unsupported_action")?;
                if patch.insert(key, desired.unwrap_or(!old)).is_some() {
                    return Err("conflicting_state");
                }
            }
        }
        use WindowProperty::*;
        if (patch.get(&Above) == Some(&true) && patch.get(&Below) == Some(&true))
            || (patch.contains_key(&Maximized)
                && (patch.contains_key(&MaximizedVert) || patch.contains_key(&MaximizedHorz)))
        {
            return Err("conflicting_state");
        }
        self.patch(&change.id, WindowPatch::Properties(patch)).await
    }

    async fn patch(&self, id: &str, patch: WindowPatch) -> Result<VerifiedWindowChange> {
        if match &patch {
            WindowPatch::Geometry(p) => p.is_empty(),
            WindowPatch::Properties(p) => p.is_empty(),
        } {
            return Err("empty_change");
        }
        let raw = id.strip_prefix(&self.prefix()).ok_or("stale_id")?;
        self.apply(Request::Patch {
            id: raw.into(),
            patch: patch.clone(),
        })
        .await?;
        let mut delays = [0, 60, 150, 300].into_iter();
        while let Some(ms) = delays.next() {
            tokio::time::sleep(Duration::from_millis(ms)).await;
            let list = self.inventory(false).await.map_err(|_| "outcome_unknown")?;
            let row = lookup(&list, id).ok().flatten().ok_or("outcome_unknown")?;
            let verified = match &patch {
                WindowPatch::Geometry(p) => row
                    .geometry
                    .is_some_and(|r| p.iter().all(|(k, v)| r.coordinate(*k) == *v)),
                WindowPatch::Properties(p) => {
                    p.iter().all(|(k, v)| row.properties.get(k) == Some(v))
                }
            };
            if !verified
                && delays.len() == 0
                && let (WindowPatch::Geometry(requested), Some(actual)) = (&patch, row.geometry)
            {
                crate::recovery::geometry_mismatch(requested.clone(), actual);
                return Err("geometry_mismatch");
            }
            if verified {
                return Ok(VerifiedWindowChange {
                    backend: self.name(),
                    verified,
                    applied: Some(patch),
                });
            }
        }
        Err("outcome_unknown")
    }
}
