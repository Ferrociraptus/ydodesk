use crate::{Command, DesktopBackend, Result, accessibility, input, wm};
use rmcp::schemars::{self, JsonSchema};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};
use tokio::sync::{Mutex, RwLock};

pub fn skill(topic: &str) -> Result<&'static str> {
    Ok(match topic {
        "no-screen" => include_str!("../skills/no-screen.md"),
        "quick" => include_str!("../skills/quick.md"),
        "planning" => include_str!("../skills/planning.md"),
        "performance" => include_str!("../skills/performance.md"),
        "recipes" => include_str!("../skills/recipes.md"),
        "core" => include_str!("../prompts/SKILL.md"),
        "accessibility" => include_str!("../skills/accessibility.md"),
        "windows" => include_str!("../skills/windows.md"),
        "input" => include_str!("../skills/input.md"),
        "js" => include_str!("../skills/js.md"),
        "graphics" => include_str!("../skills/graphics.md"),
        "vision" => include_str!("../skills/vision.md"),
        "troubleshooting" => include_str!("../skills/troubleshooting.md"),
        _ => return Err("unknown_skill"),
    })
}

#[derive(Clone, Debug, clap::Args, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Ui {
    /// Return [ref,role,direct child count] for functional containers.
    #[arg(long)]
    #[serde(default)]
    pub regions: bool,
    /// Match any listed role before applying the limit.
    #[arg(long, value_delimiter = ',')]
    #[serde(default)]
    pub roles: Vec<String>,
    /// Match any of up to 32 exact accessible names before applying the row limit.
    #[arg(long, value_delimiter = ',')]
    #[serde(default)]
    pub names: Vec<String>,
    /// Require every listed AT-SPI interface, e.g. Text,EditableText.
    #[arg(long, value_delimiter = ',')]
    #[serde(default)]
    pub interfaces: Vec<String>,
    /// Estimate three JSON bytes per token (32–65536). Partial maps are incomplete.
    #[arg(long)]
    token_budget: Option<usize>,
    /// Keep actionable roles and focusable or editable elements, before the row limit.
    #[arg(long)]
    #[serde(default)]
    pub interactive_only: bool,
    /// Require keyboard focus before counting a match.
    #[arg(long)]
    #[serde(default)]
    pub focused: bool,
    #[arg(long)]
    #[serde(default)]
    pub editable: bool,
    /// Scope to the sole active AT-SPI dialog of the selected PID.
    #[arg(long)]
    #[serde(default)]
    active_dialog: bool,
    /// Project rows to objects, always including id.
    #[arg(long, value_delimiter = ',')]
    #[serde(default)]
    fields: Vec<Field>,
    /// Skip table contents and keep a reference to the table.
    #[arg(long)]
    #[serde(default)]
    pub brief: bool,
    /// Restrict rows to a role, e.g. button.
    #[arg(long)]
    role: Option<String>,
    #[arg(long)]
    pub pid: Option<u32>,
    #[arg(long)]
    #[serde(default)]
    active: bool,
    #[arg(long)]
    within: Option<String>,
    /// Maximum rows (default 64, maximum 512).
    #[arg(long)]
    limit: Option<usize>,
    #[arg(long)]
    #[serde(default)]
    diff: bool,
    #[arg(long)]
    #[serde(default)]
    bounds: bool,
    #[arg(long)]
    #[serde(default)]
    all: bool,
}

impl Ui {
    pub(crate) fn compact_defaults(&mut self) {
        if self.regions || !self.fields.is_empty() || self.token_budget.is_some() {
            return;
        }
        self.fields = vec![Field::Role, Field::Name];
        if self.bounds {
            self.fields.push(Field::Bounds);
        }
        self.token_budget = Some(320);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, clap::ValueEnum, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
enum Field {
    Id,
    Parent,
    Role,
    Name,
    Actions,
    Bounds,
    States,
    Editable,
    Readable,
    Hint,
    Folded,
}

#[derive(Clone, PartialEq, serde::Serialize)]
#[serde(untagged)]
enum CompactRow {
    Region(String, &'static str, Option<i32>),
    Full(
        String,
        String,
        &'static str,
        Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")] Option<Details>,
    ),
    Selected {
        id: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        parent: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        role: Option<&'static str>,
        #[serde(skip_serializing_if = "Option::is_none")]
        name: Option<String>,
        #[serde(flatten)]
        details: Details,
    },
}
impl CompactRow {
    fn id(&self) -> &str {
        match self {
            Self::Region(id, ..) | Self::Full(id, ..) | Self::Selected { id, .. } => id,
        }
    }
}

#[derive(Clone, Default, PartialEq, serde::Serialize)]
struct Details {
    #[serde(skip_serializing_if = "Option::is_none")]
    window_rect: Option<[i32; 4]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    actions: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    editable: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    readable: Option<Vec<&'static str>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    hint: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    hint_source: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    folded: Option<bool>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    states: Vec<&'static str>,
}

#[derive(serde::Serialize)]
pub struct TargetBinding {
    bound: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    id: Option<String>,
}
#[derive(serde::Serialize)]
pub struct UiSnapshot {
    pid: u32,
    window: Option<String>,
    partial: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    partial_reasons: Vec<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    regions: Option<Vec<CompactRow>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    items: Option<Vec<CompactRow>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    changed: Option<Vec<CompactRow>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    removed: Option<Vec<String>>,
}

#[derive(Default)]
struct Cache {
    ids: Vec<String>,
    last: Option<(String, BTreeMap<String, CompactRow>)>,
    query: Option<Ui>,
}
impl Cache {
    fn alias(&mut self, id: &str) -> Result<String> {
        if id.is_empty() {
            return Ok(String::new());
        }
        let n = match self.ids.iter().position(|v| v == id) {
            Some(n) => n + 1,
            None => {
                if self.ids.len() >= 4096 {
                    return Err("reference_limit");
                }
                self.ids.push(id.to_owned());
                self.ids.len()
            }
        };
        Ok(format!(
            "@{}{n}",
            if id.starts_with(|c: char| c.is_ascii_digit()) {
                ""
            } else {
                "w"
            }
        ))
    }
    fn resolve(&self, id: &str) -> Result<String> {
        let Some(n) = id.strip_prefix('@') else {
            return Ok(id.to_owned());
        };
        let index = n
            .trim_start_matches('w')
            .parse::<usize>()
            .ok()
            .and_then(|n| n.checked_sub(1))
            .ok_or("stale_id")?;
        let raw = self.ids.get(index).ok_or("stale_id")?;
        if n.starts_with('w') == raw.starts_with(|c: char| c.is_ascii_digit()) {
            return Err("stale_id");
        }
        Ok(raw.clone())
    }
}
#[derive(Default)]
pub struct State {
    cache: Mutex<Cache>,
    pub(crate) windows: Mutex<Option<crate::probes::Baseline>>,
    pub serial: RwLock<()>,
    pub target: Mutex<Option<BoundWindow>>,
}
#[derive(Debug, Clone, Copy, Deserialize, JsonSchema, clap::ValueEnum)]
#[serde(rename_all = "kebab-case")]
pub enum TargetTransition {
    Dialog,
    Parent,
}

#[derive(Clone)]
pub struct BoundWindow {
    id: String,
    pid: Option<u32>,
    recover: bool,
    parents: Vec<String>,
}

impl BoundWindow {
    fn matches(&self, row: &wm::WindowSnapshot) -> bool {
        row.id == self.id && row.pid == self.pid
    }

    fn receipt(&self) -> TargetBinding {
        TargetBinding {
            bound: true,
            id: Some(self.id.clone()),
        }
    }
}

tokio::task_local! {pub static TARGET:Option<BoundWindow>;}
pub async fn active() -> Result<wm::WindowSnapshot> {
    let windows = wm::inventory().await?;
    let mut rows = windows.iter().filter(|w| w.active == Some(true));
    let first = rows.next().ok_or("no_active_window")?;
    if rows.next().is_some() || windows.iter().filter(|w| w.id == first.id).count() != 1 {
        return Err("ambiguous_window");
    }
    Ok(first.clone())
}
pub async fn guard() -> Result<()> {
    crate::meter::check_input()?;
    if let Some(target) = TARGET.try_with(Clone::clone).ok().flatten()
        && !target.matches(&active().await.map_err(|_| "target_lost")?)
    {
        return Err("target_lost");
    }
    Ok(())
}

impl State {
    pub(crate) async fn window_ref(&self, id: &str) -> Result<String> {
        self.cache.lock().await.alias(id)
    }

    pub(crate) async fn binding(&self) -> Result<crate::probes::Binding> {
        let target = self.target.lock().await.clone();
        let Some(target) = target else {
            return Ok(Default::default());
        };
        Ok(crate::probes::Binding {
            bound: true,
            active: Some(target.matches(&active().await?)),
            pid: target.pid,
            window: Some(self.window_ref(&target.id).await?),
        })
    }

    pub async fn resolve(&self, id: &str) -> Result<String> {
        self.cache.lock().await.resolve(id)
    }
    pub async fn bind(
        &self,
        window: Option<String>,
        pid: Option<u32>,
        clear: bool,
        recover: bool,
        transition: Option<TargetTransition>,
    ) -> Result<TargetBinding> {
        let valid = match transition {
            Some(TargetTransition::Dialog) => {
                window.is_some() && pid.is_none() && !clear && !recover
            }
            Some(TargetTransition::Parent) => {
                window.is_none() && pid.is_none() && !clear && !recover
            }
            None => {
                window.is_some() as u8 + pid.is_some() as u8 + clear as u8 == 1
                    && !(clear && recover)
            }
        };
        if !valid {
            return Err("invalid_target");
        }
        let mut target = self.target.lock().await;
        if clear {
            *target = None;
            return Ok(TargetBinding {
                bound: false,
                id: None,
            });
        }
        input::check_unlocked().await?;
        let row = active().await?;
        if window.is_some_and(|id| row.id != id) || pid.is_some_and(|p| row.pid != Some(p)) {
            return Err("target_lost");
        }
        if let Some(step) = transition {
            let current = target.as_mut().ok_or("invalid_target")?;
            if row.pid.is_none_or(|pid| pid == 0) || row.pid != current.pid {
                return Err("target_lost");
            }
            match step {
                TargetTransition::Dialog => {
                    if row.id == current.id
                        || current.parents.contains(&row.id)
                        || current.parents.len() >= 8
                    {
                        return Err("invalid_target");
                    }
                    current
                        .parents
                        .push(std::mem::replace(&mut current.id, row.id));
                }
                TargetTransition::Parent => {
                    if current.parents.last() != Some(&row.id) {
                        return Err("target_lost");
                    }
                    current.parents.pop();
                    current.id = row.id;
                }
            }
            return Ok(current.receipt());
        }
        if recover && row.pid.is_none_or(|pid| pid == 0) {
            return Err("invalid_target");
        }
        let binding = target.insert(BoundWindow {
            id: row.id,
            pid: row.pid,
            recover,
            parents: Vec::new(),
        });
        Ok(binding.receipt())
    }
    pub async fn recover(&self) -> Result<()> {
        if !self.target.lock().await.as_ref().is_some_and(|t| t.recover) {
            return Err("rebind_required");
        }
        match self.wait_target(350).await {
            Ok(_) => Ok(()),
            Err("focus_timeout") => Err("rebind_required"),
            Err(error) => Err(error),
        }
    }
    pub async fn reviewed(&self, id: String, pid: u32) -> Result<TargetBinding> {
        let mut target = self.target.lock().await;
        input::check_unlocked().await?;
        let row = active().await?;
        if row.pid != Some(pid) || row.id != id {
            return Err("recovery_mismatch");
        }
        Ok(target
            .insert(BoundWindow {
                id,
                pid: Some(pid),
                recover: false,
                parents: Vec::new(),
            })
            .receipt())
    }
    pub async fn switch(&self, window: String, pid: u32) -> Result<TargetBinding> {
        if pid == 0 {
            return Err("invalid_target");
        }
        input::check_unlocked().await?;
        wm::DesktopBackendDispatcher::detect()
            .await?
            .refocus(&window, pid)
            .await?;
        // Keep the old guard until the active window has passed a final identity check.
        self.reviewed(window, pid)
            .await
            .map_err(|error| match error {
                "recovery_mismatch" | "no_active_window" => "target_lost",
                other => other,
            })
    }

    pub async fn refocus(&self) -> Result<TargetBinding> {
        let target = self.target.lock().await.clone().ok_or("invalid_target")?;
        let pid = target
            .pid
            .filter(|&pid| pid != 0)
            .ok_or("pid_unavailable")?;
        input::check_unlocked().await?;
        wm::DesktopBackendDispatcher::detect()
            .await?
            .refocus(&target.id, pid)
            .await?;
        Ok(target.receipt())
    }

    pub async fn wait_target(&self, ms: u64) -> Result<TargetBinding> {
        use tokio::time::{Duration, sleep, timeout};
        if !(1..=10000).contains(&ms) {
            return Err("invalid_timeout");
        }
        let target = self.target.lock().await.clone().ok_or("invalid_target")?;
        // Never activate a window or replay the interrupted command.
        timeout(Duration::from_millis(ms), async {
            loop {
                input::check_unlocked().await?;
                match active().await {
                    Ok(w) if target.matches(&w) => return Ok(target.receipt()),
                    Ok(_) | Err("no_active_window") => sleep(Duration::from_millis(75)).await,
                    Err(e) => return Err(e),
                }
            }
        })
        .await
        .map_err(|_| "focus_timeout")?
    }
    pub async fn expand(&self, cmd: &mut Command) -> Result<()> {
        use Command::*;
        let checked = match cmd {
            Fill(request) => {
                request.validate()?;
                Some((&mut request.id, &mut request.checks))
            }
            Dialog(request) => {
                request.validate()?;
                Some((&mut request.id, &mut request.checks))
            }
            _ => None,
        };
        if let Some((id, checks)) = checked {
            let cache = self.cache.lock().await;
            *id = cache.resolve(id)?;
            if let Some(checks) = checks {
                for check in &mut checks.0 {
                    check.id = cache.resolve(&check.id)?;
                }
            }
            return Ok(());
        }
        if let Expect { checks, timeout_ms } = cmd {
            checks.validate(timeout_ms.unwrap_or(1500))?;
            let cache = self.cache.lock().await;
            for check in &mut checks.0 {
                check.id = cache.resolve(&check.id)?;
            }
            return Ok(());
        }
        if let Color(request) = cmd {
            let cache = self.cache.lock().await;
            for id in [&mut request.red, &mut request.green, &mut request.blue] {
                *id = cache.resolve(id)?;
            }
            return Ok(());
        }
        if let Values { ids, .. } = cmd {
            if !(1..=16).contains(&ids.len()) {
                return Err("invalid_count");
            }
            let cache = self.cache.lock().await;
            for id in ids {
                *id = cache.resolve(id)?;
            }
            return Ok(());
        }
        let id = match cmd {
            Inspect { id }
            | Read { id, .. }
            | Act { id, .. }
            | Focus { id }
            | Text { id, .. }
            | Cell { id, .. }
            | Caret { id, .. }
            | SelectText { id, .. }
            | SetValue { id, .. }
            | Window { id, .. } => Some(id),
            Wait { id, watch, .. } => id.as_mut().or(watch.reference()),
            Recover { window, .. } | Switch { window, .. } => Some(window),
            Target { window, .. } => window.as_mut(),
            Find(q) => q.within.as_mut(),
            Screenshot { element, .. } => element.as_mut(),
            Ui(q) => q.within.as_mut(),
            WindowSearch(q) => q.id.as_mut(),
            App(q) if matches!(q.operation, crate::apps::Op::Wait | crate::apps::Op::Focus) => {
                q.query.as_mut()
            }
            WindowGeometry(q) => Some(&mut q.id),
            WindowState(q) => Some(&mut q.id),
            _ => None,
        };
        if let Some(id) = id {
            *id = self.resolve(id).await?;
        }
        Ok(())
    }
}

impl DesktopBackend {
    pub async fn access(&self) -> Result<&atspi_connection::AccessibilityConnection> {
        self.access
            .get_or_try_init(|| async {
                atspi_connection::AccessibilityConnection::new()
                    .await
                    .map_err(|_| "atspi_unavailable")
            })
            .await
    }
    pub async fn repeat_ui(&self) -> Result<Ui> {
        let mut query = self
            .agent
            .cache
            .lock()
            .await
            .query
            .clone()
            .ok_or("snapshot_required")?;
        query.diff = true;
        Ok(query)
    }
    pub async fn ui(&self, mut q: Ui) -> Result<UiSnapshot> {
        crate::meter::query(q.diff);
        if q.token_budget.is_some_and(|n| !(32..=65536).contains(&n))
            || q.roles.len() > 32
            || q.names.len() > 32
            || q.names.iter().any(|name| name.len() > 512)
            || q.interfaces.len() > 32
        {
            return Err("invalid_limit");
        }
        if (q.role.is_some() && !q.roles.is_empty())
            || (q.regions && (!q.fields.is_empty() || q.bounds))
        {
            return Err("invalid_target");
        }
        input::check_unlocked().await?;
        if q.pid.is_some() && q.active {
            return Err("invalid_target");
        }
        let window = if q.pid.is_none() {
            Some(active().await?)
        } else {
            None
        };
        let pid = q
            .pid
            .or_else(|| window.as_ref()?.pid)
            .ok_or("pid_unavailable")?;
        let mut cache = self.agent.cache.lock().await;
        let original = q.clone();
        if q.active_dialog {
            if q.within.is_some() {
                return Err("invalid_target");
            }
            let dialogs = accessibility::dialogs(self.access().await?, pid).await?;
            q.within = Some(match dialogs.as_slice() {
                [id] => id.clone(),
                [] => return Err("dialog_not_found"),
                _ => return Err("ambiguous_dialog"),
            });
        }
        let wid = window.as_ref().map(|w| cache.alias(&w.id)).transpose()?;
        let key = format!(
            "{pid}:{wid:?}:{:?}:{}:{}:{:?}:{}:{:?}:{}:{}:{}:{}:{:?}:{:?}:{:?}:{}:{:?}",
            q.within,
            q.bounds,
            q.all,
            q.limit,
            q.brief,
            q.role,
            q.focused,
            q.editable,
            q.active_dialog,
            q.interactive_only,
            q.fields,
            (&q.roles, &q.names),
            q.interfaces,
            q.regions,
            q.token_budget
        );
        let full = q.fields.is_empty();
        let has = |field| full || q.fields.contains(&field);
        let cmd = accessibility::Find {
            pid,
            name: None,
            role: q.role.clone(),
            state: (!q.all).then(|| "showing".into()),
            all: false,
            within: q.within.clone(),
            exact: false,
            compact: q.regions
                || ![
                    Field::Actions,
                    Field::Hint,
                    Field::Editable,
                    Field::Readable,
                    Field::States,
                ]
                .into_iter()
                .any(has),
            bounds: q.bounds || q.fields.contains(&Field::Bounds),
            timeout_ms: None,
            limit: Some(q.limit.unwrap_or(64)),
        };
        let tree =
            accessibility::walk(self.access().await?, &cmd, &mut None, true, Some(&q)).await?;
        let mut rows = BTreeMap::new();
        let mut items = Vec::new();
        let mut partial = tree.partial();
        let mut partial_reasons = tree.partial_reasons;
        // Reserve space for the envelope, including an empty diff/removal list.
        let mut remaining = q.token_budget.map(|n| (n * 3).saturating_sub(156));
        for row in tree.items {
            let id = cache.alias(&row.id)?;
            let parent = has(Field::Parent)
                .then(|| cache.alias(row.parent.as_deref().unwrap_or_default()))
                .transpose()?;
            let states = row
                .states
                .unwrap_or_default()
                .into_iter()
                .filter(|s| {
                    matches!(
                        *s,
                        "focused" | "active" | "checked" | "selected" | "expanded" | "pressed"
                    )
                })
                .collect();
            let details = Details {
                actions: row.actions.filter(|_| has(Field::Actions)),
                window_rect: row.window_rect.filter(|_| has(Field::Bounds)),
                editable: row.editable.filter(|_| has(Field::Editable)),
                readable: row.readable.filter(|_| has(Field::Readable)),
                hint: row.hint.filter(|_| has(Field::Hint)),
                hint_source: row.hint_source.filter(|_| has(Field::Hint)),
                folded: row.folded.filter(|_| has(Field::Folded)),
                states: if has(Field::States) {
                    states
                } else {
                    Vec::new()
                },
            };
            let item = if q.regions {
                CompactRow::Region(id.clone(), row.role, row.children.flatten())
            } else if full {
                CompactRow::Full(
                    id.clone(),
                    parent.unwrap_or_default(),
                    row.role,
                    row.name,
                    (details != Details::default()).then_some(details),
                )
            } else {
                CompactRow::Selected {
                    id: id.clone(),
                    parent,
                    role: has(Field::Role).then_some(row.role),
                    name: row.name.filter(|_| has(Field::Name)),
                    details,
                }
            };
            if let Some(bytes) = &mut remaining {
                let cost = serde_json::to_vec(&item)
                    .map_err(|_| "invalid_reply")?
                    .len()
                    + 1;
                if cost > *bytes {
                    partial = true;
                    partial_reasons.push("token_budget");
                    break;
                }
                *bytes -= cost;
            }
            rows.insert(id, item.clone());
            items.push(item);
        }
        let mut result = UiSnapshot {
            pid,
            window: wid,
            partial,
            partial_reasons,
            regions: None,
            items: None,
            changed: None,
            removed: None,
        };
        if q.diff {
            let (_, old) = cache
                .last
                .as_ref()
                .filter(|(k, _)| *k == key)
                .ok_or("snapshot_required")?;
            result.changed = Some(
                items
                    .into_iter()
                    .filter(|v| old.get(v.id()) != Some(v))
                    .collect(),
            );
            if !partial {
                let removed: Vec<_> = old
                    .keys()
                    .filter(|k| !rows.contains_key(*k))
                    .cloned()
                    .collect();
                if remaining
                    .is_some_and(|n| removed.iter().map(|id| id.len() + 3).sum::<usize>() > n)
                {
                    result.partial = true;
                    result.partial_reasons.push("token_budget");
                    return Ok(result);
                }
                result.removed = Some(removed);
            }
        } else if q.regions {
            result.regions = Some(items);
        } else {
            result.items = Some(items);
        }
        cache.query = Some(original);
        cache.last = Some((key, rows));
        Ok(result)
    }
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(transparent)]
pub struct VecSteps(Vec<Value>);
pub fn parse_steps(raw: &str) -> Result<VecSteps> {
    serde_json::from_str(raw).map_err(|_| "invalid_script")
}

#[derive(Default)]
pub struct Progress {
    pub step: usize,
    pub executed: usize,
    pub diagnostic: Option<Value>,
}

fn substitute(value: &mut Value, vars: &HashMap<String, Value>) -> Result<()> {
    let Some(name) = value.as_str().and_then(|s| s.strip_prefix('$')) else {
        return Ok(());
    };
    if let Some(bound) = name.strip_suffix(".window") {
        *value = vars.get(bound).ok_or("unknown_variable")?["window"]
            .as_str()
            .map(Value::from)
            .ok_or("missing_target")?;
        return Ok(());
    }
    let v = vars.get(name).ok_or("unknown_variable")?;
    let target = if let Some(items) = v["items"].as_array() {
        if items.len() != 1
            || v["truncated"] == true
            || v["partial"] == true
            || v["skipped"].as_u64().unwrap_or_default() > 0
        {
            return Err("ambiguous_target");
        }
        &items[0]
    } else {
        v
    };
    *value = target["id"]
        .as_str()
        .map(Value::from)
        .ok_or("missing_target")?;
    Ok(())
}

impl DesktopBackend {
    pub async fn script(
        &self,
        steps: VecSteps,
        control: bool,
        strict: bool,
        progress: &mut Progress,
    ) -> Result<Value> {
        if !control {
            return Err("read_only");
        }
        if !(1..=32).contains(&steps.0.len()) {
            return Err("invalid_script");
        }
        let mut plan = Vec::new();
        for (i, mut step) in steps.0.into_iter().enumerate() {
            progress.step = i + 1;
            let map = step.as_object_mut().ok_or("invalid_script")?;
            let bind = map.remove("as");
            let inverse = map.remove("if_not");
            let negate = inverse.is_some();
            if negate && map.contains_key("if") {
                return Err("invalid_script");
            }
            let condition = inverse.or_else(|| map.remove("if"));
            if matches!(
                map.get("cmd").and_then(Value::as_str),
                Some("script" | "js" | "transaction" | "recover" | "schema")
            ) || bind.iter().chain(&condition).any(|s| !s.is_string())
            {
                return Err("invalid_script");
            }
            match Command::deserialize(&step).map_err(|error| {
                progress.diagnostic = Some(crate::diagnostic(error, 1, &step));
                "invalid_command"
            })? {
                Command::Expect { checks, timeout_ms } => {
                    checks.validate(timeout_ms.unwrap_or(1500))?
                }
                Command::Fill(request) => request.validate()?,
                Command::Dialog(request) => request.validate()?,
                Command::Observe(request) => request.validate()?,
                Command::VerifyFile(request) => request.validate()?,
                _ => {}
            }
            plan.push((step, bind, condition, negate));
        }
        let mut vars = HashMap::<String, Value>::new();
        let mut result = Value::Null;
        for (i, (mut step, bind, condition, negate)) in plan.into_iter().enumerate() {
            progress.step = i + 1;
            if let Some(cond) = condition {
                let v = vars
                    .get(cond.as_str().unwrap().trim_start_matches('$'))
                    .ok_or("unknown_variable")?;
                let absent = v["items"].as_array().is_some_and(Vec::is_empty)
                    || v["matched"] == false
                    || v["accepted"] == false;
                if negate
                    && absent
                    && (v["partial"] == true
                        || v["truncated"] == true
                        || v["skipped"].as_u64().unwrap_or_default() > 0)
                {
                    return Err("incomplete_inventory");
                }
                if absent != negate {
                    continue;
                }
            }
            for field in [
                "id",
                "within",
                "window",
                "changed",
                "closed",
                "window_active",
                "red",
                "green",
                "blue",
            ] {
                if let Some(value) = step.get_mut(field) {
                    substitute(value, &vars)?;
                }
            }
            if let Some(ids) = step.get_mut("ids").and_then(Value::as_array_mut) {
                for value in ids {
                    substitute(value, &vars)?;
                }
            }
            let observe = step["cmd"] == "observe";
            if let Some(checks) = step.get_mut("checks").and_then(Value::as_array_mut) {
                for check in checks {
                    if observe {
                        for key in ["text", "value", "focused"] {
                            if let Some(id) = check.get_mut(key) {
                                substitute(id, &vars)?;
                            }
                        }
                    } else {
                        substitute(&mut check["id"], &vars)?;
                    }
                }
            }
            let cmd = serde_json::from_value(step).map_err(|_| "invalid_command")?;
            result = json!(self.dispatch(cmd, control).await?);
            progress.executed += 1;
            if strict && (result["matched"] == false || result["accepted"] == false) {
                return Err("condition_failed");
            }
            if let Some(key) = bind {
                vars.insert(key.as_str().unwrap().to_owned(), result.clone());
            }
        }
        Ok(json!({"executed":progress.executed,"result":result}))
    }
}
