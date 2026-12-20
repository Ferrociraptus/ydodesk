use super::{DesktopBackendDispatcher, Request, Result, Value, json, lookup};
use regex::RegexBuilder;
use std::time::Duration;

#[derive(Debug, clap::Args, serde::Deserialize, rmcp::schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
#[serde(deny_unknown_fields)]
pub struct Search {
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
    titles: bool,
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

#[derive(Debug, clap::Args, serde::Deserialize, rmcp::schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
#[serde(deny_unknown_fields)]
pub struct Geometry {
    pub(crate) id: String,
    #[arg(long, allow_hyphen_values = true)]
    x: Option<String>,
    #[arg(long, allow_hyphen_values = true)]
    y: Option<String>,
    #[arg(long)]
    width: Option<String>,
    #[arg(long)]
    height: Option<String>,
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
    pub(super) async fn search(&self, query: Search) -> Result<Value> {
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
        let rows = list["items"].as_array_mut().ok_or("invalid_reply")?;
        rows.retain(|row| {
            let matches = |field: &&str| {
                row[*field]
                    .as_str()
                    .is_some_and(|s| re.as_ref().is_some_and(|r| r.is_match(s)))
            };
            let mut selected = fields
                .iter()
                .filter(|f| query.field.is_empty() || query.field.iter().any(|i| i == **f));
            query.id.as_ref().is_none_or(|id| row["id"] == *id)
                && query.pid.is_none_or(|n| row["pid"] == n)
                && query.workspace.is_none_or(|n| {
                    row["workspace"] == n || row["properties"]["all_workspaces"] == true
                })
                && (!query.active || row["active"] == true)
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
                if let Some(obj) = row.as_object_mut() {
                    obj.remove("title");
                }
            }
        }
        if more {
            list["truncated"] = json!(true);
        }
        Ok(list)
    }

    pub(super) async fn pointer(&self) -> Result<Value> {
        if !self.0.pointer_readback() {
            return Err("pointer_unavailable");
        }
        let mut data = self
            .call(Request {
                op: "pointer",
                ..Default::default()
            })
            .await?;
        if let Some(id) = data["id"].as_str() {
            data["id"] = json!(format!("{}{id}", self.prefix()));
        }
        Ok(data)
    }

    pub(super) async fn place(&self, geometry: Geometry) -> Result<Value> {
        let before = self.inventory(false).await?;
        let row = lookup(&before, &geometry.id)?.ok_or("stale_id")?;
        let mut patch = json!({});
        for (i, (key, spec)) in [
            ("x", geometry.x),
            ("y", geometry.y),
            ("width", geometry.width),
            ("height", geometry.height),
        ]
        .into_iter()
        .enumerate()
        {
            let Some(raw) = spec else { continue };
            let old = row["geometry"][key].as_i64().ok_or("unsupported_action")?;
            let dim = if i % 2 == 0 { "width" } else { "height" };
            let length = row["screen"][dim].as_i64().unwrap_or(0);
            let origin = if i < 2 && !geometry.relative {
                row["screen"][key].as_i64().unwrap_or(0)
            } else {
                0
            };
            let mut n = coordinate(&raw, origin, length)?;
            if i < 2 && geometry.relative {
                n = n.saturating_add(old);
            }
            if !(-100000..=100000).contains(&n) || (i >= 2 && n <= 0) {
                return Err("invalid_geometry");
            }
            patch[key] = json!(n);
        }
        if self.0.paired_geometry() {
            for (a, b) in [("x", "y"), ("width", "height")] {
                if !patch[a].is_null() || !patch[b].is_null() {
                    for k in [a, b] {
                        if patch[k].is_null() {
                            patch[k] = row["geometry"][k].clone();
                        }
                    }
                }
            }
        }
        self.patch(&geometry.id, "geometry", patch).await
    }

    pub(super) async fn properties(&self, change: Properties) -> Result<Value> {
        let before = self.inventory(false).await?;
        let row = lookup(&before, &change.id)?.ok_or("stale_id")?;
        let mut patch = json!({});
        for (names, desired) in [
            (change.add, Some(true)),
            (change.remove, Some(false)),
            (change.toggle, None),
        ] {
            for key in names {
                let key = key.to_ascii_lowercase().replace('-', "_");
                let old = row["properties"][&key]
                    .as_bool()
                    .ok_or("unsupported_action")?;
                if !patch[&key].is_null() {
                    return Err("conflicting_state");
                }
                patch[key] = json!(desired.unwrap_or(!old));
            }
        }
        if (patch["above"] == true && patch["below"] == true)
            || (!patch["maximized"].is_null()
                && (!patch["maximized_vert"].is_null() || !patch["maximized_horz"].is_null()))
        {
            return Err("conflicting_state");
        }
        self.patch(&change.id, "properties", patch).await
    }

    async fn patch(&self, id: &str, op: &'static str, patch: Value) -> Result<Value> {
        let fields = patch
            .as_object()
            .filter(|p| !p.is_empty())
            .ok_or("empty_change")?;
        let raw = id.strip_prefix(&self.prefix()).ok_or("stale_id")?;
        crate::input::check_unlocked().await?;
        self.call(Request {
            op,
            id: raw.into(),
            patch: patch.clone(),
            ..Default::default()
        })
        .await?;
        for ms in [0, 60, 150, 300] {
            tokio::time::sleep(Duration::from_millis(ms)).await;
            let list = self.inventory(false).await.map_err(|_| "outcome_unknown")?;
            let row = lookup(&list, id).ok().flatten().ok_or("outcome_unknown")?;
            if fields.iter().all(|(k, v)| row[op][k] == *v) {
                return Ok(json!({"backend":self.name(),"verified":true,"applied":patch}));
            }
        }
        Err("outcome_unknown")
    }
}
