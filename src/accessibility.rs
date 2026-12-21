#[path = "dialog.rs"]
pub(crate) mod dialog;
mod model;
use crate::{DesktopBackend, Result, backend::AccessibilityBackend};
use atspi::{
    CoordType, ObjectRef, ObjectRefOwned as Object, Role, State, StateSet,
    proxy::{
        accessible::ObjectRefExt,
        proxy_ext::{Proxies, ProxyExt},
    },
};
use atspi_connection::AccessibilityConnection;
use futures_util::{StreamExt, stream};
pub use model::*;
use std::collections::{HashSet, VecDeque};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::time::Duration;
use tokio::time::timeout;
use zbus::{Connection, fdo::DBusProxy, zvariant::ObjectPath};

const FANOUT: usize = 8;
const BUDGET: usize = 512;

struct Node {
    object: Object,
    role: Role,
    name: String,
    states: StateSet,
}

impl Node {
    // A cross-process freshness check, never an authorization credential.
    fn id(&self, pid: u32) -> String {
        let mut hash = DefaultHasher::new();
        let volatile = matches!(self.role, Role::Window | Role::Frame | Role::Dialog);
        (
            &self.object,
            self.role,
            if volatile { "" } else { &self.name },
        )
            .hash(&mut hash);
        format!("{pid}:{:016x}:{}", hash.finish(), self.object.path_as_str())
    }

    fn matches(
        &self,
        name: &Option<String>,
        role: &Option<String>,
        state: &Option<String>,
    ) -> bool {
        name.as_ref()
            .is_none_or(|n| self.name.to_lowercase().contains(&n.to_lowercase()))
            && role
                .as_ref()
                .is_none_or(|r| self.role.name().eq_ignore_ascii_case(r))
            && state.as_ref().is_none_or(|s| {
                self.states
                    .iter()
                    .any(|v| v.to_static_str().eq_ignore_ascii_case(s))
            })
    }

    fn summary(&self, pid: u32, names: bool) -> Element {
        Element {
            id: self.id(pid),
            role: self.role.name(),
            pid: Some(pid),
            states: Some(self.states.iter().map(|s| s.to_static_str()).collect()),
            name: names.then(|| self.name.chars().take(120).collect()),
            ..Default::default()
        }
    }
}

async fn inspect(bus: &Connection, object: Object, descend: bool) -> Result<(Node, Vec<Object>)> {
    inspect_tree(bus, object, descend, false).await
}

async fn inspect_tree(
    bus: &Connection,
    object: Object,
    descend: bool,
    brief: bool,
) -> Result<(Node, Vec<Object>)> {
    let a = object
        .as_accessible_proxy(bus)
        .await
        .map_err(|_| "stale_id")?;
    let (role, states) = tokio::try_join!(a.get_role(), a.get_state()).map_err(|_| "stale_id")?;
    if role == Role::PasswordText || states.intersects(State::Defunct | State::Stale) {
        return Err("unavailable_element");
    }
    let (name, children) = tokio::join!(a.name(), async {
        if descend && !(brief && role == Role::Table) {
            a.get_children().await
        } else {
            Ok(Vec::new())
        }
    });
    let name = name.map_err(|_| "stale_id")?;
    drop(a);
    Ok((
        Node {
            object,
            role,
            name,
            states,
        },
        children.map_err(|_| "children_unavailable")?,
    ))
}

pub(crate) async fn app_roots(
    access: &AccessibilityConnection,
    pid: Option<u32>,
) -> Result<Vec<(u32, Object)>> {
    let root = access
        .root_accessible_on_registry()
        .await
        .map_err(|_| "registry_unavailable")?;
    let apps = root
        .get_children()
        .await
        .map_err(|_| "registry_unavailable")?;
    let dbus = DBusProxy::new(access.connection())
        .await
        .map_err(|_| "registry_unavailable")?;
    let rows = stream::iter(apps)
        .map(|app| {
            let dbus = &dbus;
            async move {
                let owner = dbus
                    .get_connection_unix_process_id(app.name()?.clone().into())
                    .await
                    .ok()?;
                pid.is_none_or(|p| owner == p).then_some((owner, app))
            }
        })
        .buffered(FANOUT)
        .filter_map(std::future::ready)
        .collect::<Vec<_>>()
        .await;
    if rows.is_empty() && pid.is_some() {
        return Err("app_not_found");
    }
    Ok(rows)
}

async fn list(access: &AccessibilityConnection, cmd: &Listing) -> Result<Inventory> {
    let bus = access.connection();
    let (pid, titles) = match cmd {
        Listing::Windows { pid, titles } => (*pid, *titles),
        _ => (None, false),
    };
    let roots = app_roots(access, pid).await?;
    let total = roots.len();
    let results = stream::iter(roots)
        .map(|(pid, app)| async move {
            timeout(Duration::from_millis(450), async {
                let proxy = app.as_accessible_proxy(bus).await.ok()?;
                if matches!(cmd, Listing::Apps) {
                    let name: String = proxy.name().await.ok()?.chars().take(100).collect();
                    return Some(vec![Entry::App { pid, name }]);
                }
                let mut windows = Vec::new();
                for child in proxy.get_children().await.ok()?.into_iter().take(64) {
                    if matches!(cmd, Listing::Snapshot) && child.name() == app.name() {
                        let window = child.as_accessible_proxy(bus).await.ok()?;
                        let states = window.get_state().await.ok()?;
                        windows.push(Entry::Activity {
                            pid,
                            active: states.contains(State::Active),
                        });
                        continue;
                    }
                    if child.name() == app.name()
                        && let Ok((node, _)) = inspect(bus, child, false).await
                    {
                        windows.push(Entry::Window(Box::new(node.summary(pid, titles))));
                    }
                }
                Some(windows)
            })
            .await
            .ok()
            .flatten()
        })
        .buffered(FANOUT)
        .filter_map(std::future::ready)
        .collect::<Vec<_>>()
        .await;
    let skipped = total - results.len();
    let items = results.into_iter().flatten().collect::<Vec<_>>();
    if matches!(cmd, Listing::Snapshot) {
        let mut active = items
            .iter()
            .filter_map(|w| match w {
                Entry::Activity { pid, active: true } => Some(*pid),
                _ => None,
            })
            .collect::<Vec<_>>();
        active.sort_unstable();
        active.dedup();
        return Ok(Inventory::Snapshot {
            apps: total,
            windows: items.len(),
            active_pids: active,
            skipped_apps: skipped,
        });
    }
    Ok(Inventory::List {
        items,
        skipped_apps: skipped,
    })
}

fn parse_id(id: &str) -> Result<(u32, ObjectPath<'_>)> {
    let mut parts = id.splitn(3, ':');
    let pid = parts
        .next()
        .and_then(|v| v.parse().ok())
        .ok_or("invalid_id")?;
    let digest = parts.next().ok_or("invalid_id")?;
    if digest.len() != 16 || u64::from_str_radix(digest, 16).is_err() {
        return Err("invalid_id");
    }
    let path = ObjectPath::try_from(parts.next().ok_or("invalid_id")?).map_err(|_| "invalid_id")?;
    Ok((pid, path))
}

async fn resolve(access: &AccessibilityConnection, id: &str) -> Result<Node> {
    let (pid, path) = parse_id(id)?;
    for (_, app) in app_roots(access, Some(pid)).await? {
        let owner = app.name().ok_or("stale_id")?.clone();
        let object = ObjectRef::new(owner, path.clone()).into();
        if let Ok((node, _)) = inspect(access.connection(), object, false).await
            && node.id(pid) == id
        {
            return Ok(node);
        }
    }
    Err("stale_id")
}

async fn describe(
    bus: &Connection,
    node: &Node,
    pid: u32,
    detailed: bool,
    compact: bool,
    bounds: bool,
) -> Result<Element> {
    let mut out = if compact {
        Element {
            id: node.id(pid),
            role: node.role.name(),
            name: Some(node.name.chars().take(120).collect()),
            ..Default::default()
        }
    } else {
        node.summary(pid, true)
    };
    if compact && !bounds {
        return Ok(out);
    }
    let proxy = node
        .object
        .as_accessible_proxy(bus)
        .await
        .map_err(|_| "stale_id")?;
    let Ok(interfaces) = proxy.proxies().await else {
        if detailed {
            return Err("interfaces_unavailable");
        }
        return Ok(out);
    };
    if bounds {
        out.window_rect = window_bounds(&interfaces).await;
    }
    if compact {
        return Ok(out);
    }
    let mut readable = Vec::new();
    if interfaces.text().await.is_ok() {
        readable.push("text");
    }
    if interfaces.value().await.is_ok() {
        readable.push("value");
    }
    if !readable.is_empty() {
        out.readable = Some(readable);
    }
    let anonymous = node.name.trim().is_empty();
    let mut action_hint = None;
    if let Ok(action) = interfaces.action().await
        && let Ok(names) = action.get_actions().await
    {
        if anonymous {
            action_hint = names
                .iter()
                .find(|a| !a.description.trim().is_empty())
                .map(|a| a.description.clone());
        }
        out.actions = Some(
            names
                .into_iter()
                .map(|a| a.name)
                .take(16)
                .collect::<Vec<_>>(),
        );
    }
    if anonymous
        && (detailed
            || out.actions.is_some()
            || matches!(node.role, Role::Button | Role::ToggleButton | Role::Image))
    {
        let desc = proxy
            .description()
            .await
            .ok()
            .filter(|s| !s.trim().is_empty());
        let hint = desc
            .map(|s| ("description", s))
            .or_else(|| action_hint.map(|s| ("action", s)));
        let hint = if hint.is_none()
            && let Ok(image) = interfaces.image().await
        {
            image.image_description().await.ok().map(|s| ("image", s))
        } else {
            hint
        };
        if let Some((source, label)) = hint
            && !label.trim().is_empty()
        {
            out.hint = Some(label.trim().chars().take(96).collect::<String>());
            out.hint_source = Some(source);
        }
    }
    if node.states.contains(State::Editable) && interfaces.editable_text().await.is_ok() {
        out.editable = Some(true);
    }
    if detailed {
        let (count, names, ()) = tokio::join!(
            proxy.child_count(),
            proxy.get_interfaces(),
            detail(&interfaces, &mut out)
        );
        out.children = Some(count.ok().filter(|n| *n >= 0));
        out.interfaces = Some(names.map_err(|_| "interfaces_unavailable")?);
    }
    Ok(out)
}

async fn find(access: &AccessibilityConnection, cmd: Find) -> Result<Tree> {
    let mut pinned = None;
    let Find {
        timeout_ms: Some(ms),
        ..
    } = cmd
    else {
        return find_once(access, &cmd, &mut pinned, false).await;
    };
    if !(1..=4000).contains(&ms) {
        return Err("invalid_timeout");
    }
    timeout(Duration::from_millis(ms), async {
        let mut delay = 50;
        loop {
            let result = find_once(access, &cmd, &mut pinned, false).await?;
            if !result.items.is_empty() {
                return Ok(result);
            }
            if result.truncated {
                return Err("search_truncated");
            }
            tokio::time::sleep(Duration::from_millis(delay)).await;
            delay = (delay * 2).min(250);
        }
    })
    .await
    .map_err(|_| "condition_timeout")?
}

pub(crate) async fn find_once(
    access: &AccessibilityConnection,
    cmd: &Find,
    pinned: &mut Option<VecDeque<Object>>,
    tree: bool,
) -> Result<Tree> {
    walk(access, cmd, pinned, tree, None).await
}

pub(crate) async fn walk(
    access: &AccessibilityConnection,
    cmd: &Find,
    pinned: &mut Option<VecDeque<Object>>,
    tree: bool,
    ui: Option<&crate::agent::Ui>,
) -> Result<Tree> {
    let regions = ui.is_some_and(|q| q.regions);
    let brief = regions || ui.is_some_and(|q| q.brief);
    let required = ui
        .into_iter()
        .flat_map(|q| &q.interfaces)
        .map(|name| {
            atspi::InterfaceSet::all()
                .iter()
                .find(|i| format!("{i:?}").eq_ignore_ascii_case(name))
                .ok_or("invalid_interface")
        })
        .collect::<Result<Vec<_>>>()?;
    let Find {
        pid,
        name,
        role,
        state,
        within,
        limit,
        exact,
        bounds,
        compact,
        all,
        ..
    } = cmd;
    let pid = *pid;
    if *exact && name.is_none() {
        return Err("missing_name");
    }
    if *bounds && pinned.is_some() {
        crate::input::check_unlocked().await?;
    }
    let limit = limit.unwrap_or(if *all { BUDGET } else { 12 });
    if !(1..=BUDGET).contains(&limit) {
        return Err("invalid_limit");
    }
    let bus = access.connection();
    let mut queue = VecDeque::new();
    if let Some(id) = within {
        if parse_id(id)?.0 != pid {
            return Err("wrong_app");
        }
        queue.push_back(resolve(access, id).await?.object);
    } else {
        for (_, root) in app_roots(access, Some(pid)).await? {
            queue.push_back(root);
        }
    }
    if let Some(first) = pinned {
        if *first != queue {
            return Err("stale_id");
        }
    } else {
        *pinned = Some(queue.clone());
    }
    let mut parents = std::collections::HashMap::<Object, String>::new();
    let mut seen = HashSet::new();
    let mut items = Vec::new();
    let mut skipped = 0;
    let mut folded = false;
    let mut traversal = false;
    let mut limited = false;
    // Large menus can consume the whole traversal budget before the document pane.
    let prefer_content = ui.is_some_and(|q| q.focused || q.editable)
        || required.contains(&atspi::Interface::EditableText);
    let mut menus = VecDeque::new();
    while (!queue.is_empty() || !menus.is_empty()) && seen.len() < BUDGET {
        if queue.is_empty() {
            std::mem::swap(&mut queue, &mut menus);
        }
        let count = queue.len().min(FANOUT).min(BUDGET - seen.len());
        let batch: Vec<_> = queue
            .drain(..count)
            .filter(|x| seen.insert(x.clone()))
            .collect();
        let mut nodes = stream::iter(batch)
            .map(|o| {
                let required = &required;
                async move {
                    let (node, children) = timeout(
                        Duration::from_millis(450),
                        inspect_tree(bus, o, true, brief),
                    )
                    .await
                    .ok()?
                    .ok()?;
                    let matches = if required.is_empty() {
                        Some(true)
                    } else {
                        timeout(Duration::from_millis(450), async {
                            let proxy = node.object.as_accessible_proxy(bus).await.ok()?;
                            let set = proxy.get_interfaces().await.ok()?;
                            Some(required.iter().all(|i| set.contains(*i)))
                        })
                        .await
                        .ok()
                        .flatten()
                    };
                    Some((node, children, matches))
                }
            })
            .buffered(FANOUT);
        while let Some(result) = nodes.next().await {
            let Some((node, children, interfaces)) = result else {
                skipped += 1;
                continue;
            };
            if interfaces.is_none() {
                skipped += 1;
            }
            let child_count = if brief && node.role == Role::Table {
                None
            } else {
                Some(children.len() as i32)
            };
            let include = interfaces == Some(true)
                && (!*exact || Some(&node.name) == name.as_ref())
                && (!regions
                    || matches!(
                        node.role.name(),
                        "frame"
                            | "window"
                            | "dialog"
                            | "alert"
                            | "menu bar"
                            | "tool bar"
                            | "panel"
                            | "page tab list"
                            | "document frame"
                            | "document web"
                            | "document text"
                            | "status bar"
                            | "table"
                            | "tree"
                            | "list"
                            | "scroll pane"
                            | "split pane"
                            | "form"
                            | "section"
                            | "canvas"
                    ))
                && node.matches(name, role, state)
                && ui.is_none_or(|q| {
                    (q.roles.is_empty()
                        || q.roles
                            .iter()
                            .any(|r| node.role.name().eq_ignore_ascii_case(r)))
                        && (q.names.is_empty() || q.names.contains(&node.name))
                        && (!q.focused || node.states.contains(State::Focused))
                        && (!q.editable || node.states.contains(State::Editable))
                        && (!q.interactive_only
                            || node
                                .states
                                .intersects(State::Editable | State::Focusable | State::Selectable)
                            || matches!(
                                node.role,
                                Role::Button
                                    | Role::PushButtonMenu
                                    | Role::CheckBox
                                    | Role::CheckMenuItem
                                    | Role::ComboBox
                                    | Role::Entry
                                    | Role::Link
                                    | Role::ListItem
                                    | Role::MenuItem
                                    | Role::PageTab
                                    | Role::RadioButton
                                    | Role::RadioMenuItem
                                    | Role::Slider
                                    | Role::SpinButton
                                    | Role::ToggleButton
                                    | Role::ScrollBar
                            ))
                })
                && (!tree
                    || regions
                    || !node.name.is_empty()
                    || !matches!(node.role, Role::Filler | Role::Panel | Role::Unknown));
            let parent = parents.get(&node.object).cloned().unwrap_or_default();
            if brief && node.role == Role::Table {
                folded = true;
            }
            let pending = if prefer_content && matches!(node.role, Role::MenuBar | Role::Menu) {
                &mut menus
            } else {
                &mut queue
            };
            for child in children {
                if pending.len() >= BUDGET {
                    traversal = true;
                    break;
                }
                if child.name() == node.object.name() && !seen.contains(&child) {
                    if tree {
                        parents.entry(child.clone()).or_insert_with(|| {
                            if include {
                                node.id(pid)
                            } else {
                                parent.clone()
                            }
                        });
                    }
                    pending.push_back(child);
                }
            }
            if include {
                if items.len() == limit {
                    limited = true;
                    break;
                }
                items.push((node, parent, child_count));
            }
        }
        if limited {
            break;
        }
    }
    let items = stream::iter(items)
        .map(|(node, parent, child_count)| async move {
            let mut row = describe(bus, &node, pid, false, *compact, *bounds).await?;
            if regions {
                row.children = Some(child_count);
            }
            if brief && node.role == Role::Table {
                row.folded = Some(true);
            }
            if tree {
                row.parent = Some(parent);
            }
            Ok::<_, &'static str>(row)
        })
        .buffered(FANOUT)
        .collect::<Vec<_>>()
        .await;
    let mut rows = Vec::new();
    for item in items {
        match item {
            Ok(row) => rows.push(row),
            Err(_) => skipped += 1,
        }
    }
    traversal |= !limited && (!queue.is_empty() || !menus.is_empty());
    let partial_reasons = [
        (folded, "folded"),
        (traversal, "traversal"),
        (limited, "limit"),
        (skipped > 0, "skipped"),
    ]
    .into_iter()
    .filter_map(|(present, reason)| present.then_some(reason))
    .collect();
    Ok(Tree {
        partial_reasons,
        items: rows,
        visited: seen.len(),
        skipped,
        truncated: folded || traversal || limited,
    })
}

async fn read_content(interfaces: &Proxies<'_>, offset: i32, limit: i32) -> Result<Content> {
    if !(1..=4096).contains(&limit) {
        return Err("invalid_limit");
    }
    let (text, value) = tokio::join!(interfaces.text(), interfaces.value());
    if text.is_err() && value.is_err() {
        return Err("not_readable");
    }
    let read_text = async {
        let Ok(text) = text else { return Ok(None) };
        let count = text
            .character_count()
            .await
            .map_err(|_| "text_unavailable")?;
        if !(0..=count).contains(&offset) {
            return Err("invalid_offset");
        }
        // AT-SPI offsets count characters and the upper bound is exclusive.
        let end = offset.saturating_add(limit).min(count);
        let page = if offset == end {
            String::new()
        } else {
            text.get_text(offset, end)
                .await
                .map_err(|_| "text_unavailable")?
        };
        let bounded = page
            .chars()
            .take((end - offset) as usize)
            .collect::<String>();
        Ok(Some((bounded, count, end < count)))
    };
    let read_value = async {
        let Ok(value) = value else { return Ok(None) };
        let (current, min, max, step) = tokio::join!(
            value.current_value(),
            value.minimum_value(),
            value.maximum_value(),
            value.minimum_increment()
        );
        let Some(number) = current.ok().filter(|n| n.is_finite()) else {
            return Err("value_unavailable");
        };
        Ok(Some((number, min.ok(), max.ok(), step.ok())))
    };
    let (text, value) = tokio::join!(read_text, read_value);
    Ok(Content {
        text: text?.map(|(text, characters, truncated)| TextPage {
            text,
            characters,
            offset,
            truncated,
        }),
        number: value?.map(|(value, min, max, step)| NumericValue {
            value,
            min,
            max,
            step,
        }),
    })
}

async fn window_bounds(proxies: &Proxies<'_>) -> Option<[i32; 4]> {
    if let Ok(component) = proxies.component().await
        && let Ok((x, y, w, h)) = component.get_extents(CoordType::Window).await
        && w > 0
        && h > 0
        && x != i32::MIN
        && y != i32::MIN
    {
        return Some([x, y, w, h]);
    }
    None
}

async fn detail(proxies: &Proxies<'_>, out: &mut Element) {
    out.window_rect = window_bounds(proxies).await;
    if let Ok(text) = proxies.text().await {
        let (caret, selections) = tokio::join!(text.caret_offset(), text.get_n_selections());
        out.caret = Some(caret.ok().filter(|n| *n >= 0));
        out.selections = Some(selections.ok().filter(|n| *n >= 0));
    }
}

#[derive(Clone, Debug, serde::Deserialize, rmcp::schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
#[serde(deny_unknown_fields)]
pub struct Check {
    pub id: String,
    text: Option<String>,
    value: Option<f64>,
    state: Option<String>,
}

#[derive(Clone, Debug, serde::Deserialize, rmcp::schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
#[serde(transparent)]
pub struct Checks(pub Vec<Check>);

#[derive(Clone, Debug, clap::Args, serde::Deserialize, rmcp::schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
#[serde(deny_unknown_fields)]
pub struct Fill {
    pub id: String,
    #[serde(alias = "text")]
    value: String,
    /// JSON array of independent expectations, as for expect.
    #[arg(long, value_parser=parse_checks)]
    pub checks: Option<Checks>,
    /// Verification budget in milliseconds (1–4000, default 1500).
    #[arg(long)]
    timeout_ms: Option<u64>,
}

#[derive(serde::Serialize)]
pub struct FillReceipt {
    accepted: bool,
    matched: bool,
    effect_verified: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    refreshed_id: Option<String>,
}

#[derive(Debug, clap::Args, serde::Deserialize, rmcp::schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
#[serde(deny_unknown_fields)]
pub struct Transfer {
    from: String,
    to: String,
    #[arg(long, requires = "column")]
    row: Option<i32>,
    #[arg(long, requires = "row")]
    column: Option<i32>,
    /// Abort before editing if source text differs.
    #[arg(long)]
    expect: Option<String>,
}

impl Transfer {
    pub async fn apply(self, backend: &DesktopBackend) -> Result<FillReceipt> {
        crate::input::check_unlocked().await?;
        let source = backend.agent.resolve(&self.from).await?;
        let id = backend.agent.resolve(&self.to).await?;
        let source = match (self.row, self.column) {
            (None, None) => source,
            (Some(r), Some(c)) => backend.cell(&source, r, c).await?.item.id,
            _ => return Err("invalid_cell"),
        };
        let page = backend
            .read(&source, 0, 4096)
            .await?
            .text
            .ok_or("not_readable")?;
        if page.truncated || page.text.is_empty() || self.expect.is_some_and(|s| s != page.text) {
            return Err("source_mismatch");
        }
        Fill {
            id,
            value: page.text,
            checks: None,
            timeout_ms: None,
        }
        .apply(backend)
        .await
    }
}

impl Fill {
    pub fn validate(&self) -> Result<()> {
        if self.value.chars().count() > 4096 {
            return Err("invalid_condition");
        }
        let ms = self.timeout_ms.unwrap_or(1500);
        if !(1..=4000).contains(&ms) {
            return Err("invalid_timeout");
        }
        if let Some(checks) = &self.checks {
            if checks.0.len() > 15 {
                return Err("invalid_count");
            }
            checks.validate(ms)?;
        }
        Ok(())
    }

    pub async fn apply(self, backend: &DesktopBackend) -> Result<FillReceipt> {
        self.validate()?;
        let access = backend.access().await?;
        let mut checks = self.checks.unwrap_or_else(|| Checks(Vec::new()));
        let effect_verified = checks.0.iter().any(|c| c.id != self.id);
        for check in &checks.0 {
            resolve(access, &check.id).await?;
        }
        let editor = resolve(access, &self.id).await?;
        crate::input::check_unlocked().await?;
        checks.0.push(Check {
            id: self.id.clone(),
            text: Some(self.value.clone()),
            value: None,
            state: None,
        });
        backend
            .edit(&self.id, Edit::Text { value: self.value })
            .await?;
        // The write was accepted. A failed verification must never invite a retry.
        let refreshed_id = verify_checks(
            access,
            checks,
            self.timeout_ms.unwrap_or(1500),
            Some(&editor),
        )
        .await
        .map_err(|_| "fill_unverified")?;
        Ok(FillReceipt {
            accepted: true,
            matched: true,
            effect_verified,
            refreshed_id,
        })
    }
}

pub async fn focused(access: &AccessibilityConnection, id: &str) -> Result<bool> {
    Ok(resolve(access, id).await?.states.contains(State::Focused))
}

pub fn parse_checks(raw: &str) -> Result<Checks> {
    serde_json::from_str(raw).map_err(|_| "invalid_condition")
}

impl Checks {
    pub fn validate(&self, ms: u64) -> Result<()> {
        if !(1..=16).contains(&self.0.len()) {
            return Err("invalid_count");
        }
        if !(1..=4000).contains(&ms) {
            return Err("invalid_timeout");
        }
        for c in &self.0 {
            c.condition()?;
        }
        Ok(())
    }
}
impl Check {
    fn condition(&self) -> Result<Condition> {
        match (&self.text, self.value, &self.state) {
            (Some(t), None, None) if t.chars().count() <= 4096 => Ok(Condition::Text(t.clone())),
            (None, Some(v), None) if v.is_finite() => Ok(Condition::Value(v)),
            (None, None, Some(s)) if !s.is_empty() => Ok(Condition::State(s.clone())),
            _ => Err("invalid_condition"),
        }
    }
}

pub async fn expect(access: &AccessibilityConnection, checks: Checks, ms: u64) -> Result<Match> {
    verify_checks(access, checks, ms, None).await?;
    Ok(Match {
        matched: true,
        ..Default::default()
    })
}

// An editor may update its accessible name when the document becomes dirty.
// Only the mandatory readback can follow that rename, never a later write.
async fn editor_readback(
    bus: &Connection,
    editor: &Node,
    id: &str,
) -> Result<(Node, Option<String>)> {
    let (node, _) = inspect(bus, editor.object.clone(), false).await?;
    let refreshed = node.id(parse_id(id)?.0);
    if refreshed == id {
        return Ok((node, None));
    }
    let required = State::Focused | State::Showing | State::Editable;
    if node.role != editor.role
        || !matches!(node.role, Role::Entry | Role::Text)
        || !editor.states.contains(required)
        || !node.states.contains(required)
    {
        return Err("stale_id");
    }
    Ok((node, Some(refreshed)))
}

async fn verify_checks(
    access: &AccessibilityConnection,
    checks: Checks,
    ms: u64,
    editor: Option<&Node>,
) -> Result<Option<String>> {
    use futures_util::TryStreamExt;
    checks.validate(ms)?;
    timeout(Duration::from_millis(ms), async {
        let mut delay = 50;
        loop {
            // Re-evaluate every assertion in each round. A previously true condition can change.
            let results = stream::iter(0..checks.0.len())
                .map(|i| {
                    let check = &checks.0[i];
                    let pinned = editor.filter(|_| i + 1 == checks.0.len());
                    async move {
                        let (node, refreshed) = match pinned {
                            Some(original) => {
                                editor_readback(access.connection(), original, &check.id).await?
                            }
                            None => (resolve(access, &check.id).await?, None),
                        };
                        let matched = check
                            .condition()?
                            .observed(access.connection(), &node)
                            .await?;
                        Ok::<_, &'static str>((matched, refreshed))
                    }
                })
                .buffered(FANOUT)
                .try_collect::<Vec<_>>()
                .await?;
            if results.iter().all(|(matched, _)| *matched) {
                return Ok(results.into_iter().find_map(|(_, id)| id));
            }
            tokio::time::sleep(Duration::from_millis(delay)).await;
            delay = (delay * 2).min(250);
            crate::input::check_unlocked().await?;
        }
    })
    .await
    .map_err(|_| "condition_timeout")?
}

pub enum Condition {
    Text(String),
    Value(f64),
    State(String),
}

impl Condition {
    async fn observed(&self, bus: &Connection, node: &Node) -> Result<bool> {
        if let Self::State(state) = self {
            return Ok(node
                .states
                .iter()
                .any(|s| s.to_static_str().eq_ignore_ascii_case(state)));
        }
        let proxy = node
            .object
            .as_accessible_proxy(bus)
            .await
            .map_err(|_| "stale_id")?;
        let interfaces = proxy
            .proxies()
            .await
            .map_err(|_| "interfaces_unavailable")?;
        if let Self::Text(expected) = self {
            let text = interfaces.text().await.map_err(|_| "not_readable")?;
            let count = text
                .character_count()
                .await
                .map_err(|_| "text_unavailable")?;
            if count != expected.chars().count() as i32 {
                return Ok(false);
            }
            return Ok(count == 0
                || text
                    .get_text(0, count)
                    .await
                    .map_err(|_| "text_unavailable")?
                    == *expected);
        }
        let value = interfaces.value().await.map_err(|_| "not_readable")?;
        let actual = value
            .current_value()
            .await
            .map_err(|_| "value_unavailable")?;
        Ok(matches!(self, Self::Value(expected) if *expected == actual))
    }
}

async fn wait_for(
    access: &AccessibilityConnection,
    id: &str,
    condition: Condition,
    ms: u64,
) -> Result<Match> {
    if !(1..=4000).contains(&ms) {
        return Err("invalid_timeout");
    }
    let (pid, _) = parse_id(id)?;
    timeout(Duration::from_millis(ms), async {
        let mut node = resolve(access, id).await?;
        let mut delay = 50;
        loop {
            if condition.observed(access.connection(), &node).await? {
                return Ok(Match {
                    matched: true,
                    ..Default::default()
                });
            }
            tokio::time::sleep(Duration::from_millis(delay)).await;
            delay = (delay * 2).min(250);
            crate::input::check_unlocked().await?;
            // Revalidate the original object on its pinned owner without traversing the tree.
            node = inspect(access.connection(), node.object, false).await?.0;
            if node.id(pid) != id {
                return Err("stale_id");
            }
        }
    })
    .await
    .map_err(|_| "condition_timeout")?
}

async fn cell(access: &AccessibilityConnection, id: &str, row: i32, column: i32) -> Result<Cell> {
    let node = resolve(access, id).await?;
    let bus = access.connection();
    let proxy = node
        .object
        .as_accessible_proxy(bus)
        .await
        .map_err(|_| "stale_id")?;
    let interfaces = proxy
        .proxies()
        .await
        .map_err(|_| "interfaces_unavailable")?;
    let table = interfaces.table().await.map_err(|_| "not_table")?;
    let (rows, columns) =
        tokio::try_join!(table.n_rows(), table.n_columns()).map_err(|_| "table_unavailable")?;
    if !(0..rows).contains(&row) || !(0..columns).contains(&column) {
        return Err("invalid_cell");
    }
    let object = table
        .get_accessible_at(row, column)
        .await
        .map_err(|_| "cell_unavailable")?;
    if object.name() != node.object.name() {
        return Err("cell_unavailable");
    }
    let (target, _) = inspect(bus, object, false)
        .await
        .map_err(|_| "cell_unavailable")?;
    let item = describe(bus, &target, parse_id(id)?.0, false, false, false).await?;
    Ok(Cell {
        rows,
        columns,
        row,
        column,
        item,
    })
}

pub async fn client_size(access: &AccessibilityConnection, pid: u32) -> Result<([i32; 2], Object)> {
    let bad = "layout_unavailable";
    let bus = access.connection();
    let mut size = None;
    for (_, app) in app_roots(access, Some(pid)).await? {
        let proxy = app.as_accessible_proxy(bus).await.map_err(|_| bad)?;
        let children = proxy.get_children().await.map_err(|_| bad)?;
        if children.len() > 64 {
            return Err(bad);
        }
        for child in children {
            if child.name() != app.name() {
                return Err(bad);
            }
            let window = child.as_accessible_proxy(bus).await.map_err(|_| bad)?;
            if !window
                .get_state()
                .await
                .map_err(|_| bad)?
                .contains(State::Active)
            {
                continue;
            }
            if size.is_some() {
                return Err("ambiguous_window");
            }
            let [_, _, w, h] = window_bounds(&window.proxies().await.map_err(|_| bad)?)
                .await
                .ok_or(bad)?;
            size = Some(([w, h], child.clone()));
        }
    }
    size.ok_or(bad)
}

pub async fn element_rect(
    access: &AccessibilityConnection,
    id: &str,
    root: &Object,
) -> Result<[i32; 4]> {
    let node = resolve(access, id).await?;
    let bad = "layout_unavailable";
    if !node.states.contains(State::Showing) {
        return Err("element_not_showing");
    }
    let bus = access.connection();
    let proxy = node
        .object
        .as_accessible_proxy(bus)
        .await
        .map_err(|_| bad)?;
    let bounds = window_bounds(&proxy.proxies().await.map_err(|_| bad)?).await;
    let mut current = node.object.clone();
    for _ in 0..64 {
        if current == *root {
            return bounds.ok_or(bad);
        }
        if current.name() != root.name() {
            break;
        }
        current = current
            .as_accessible_proxy(bus)
            .await
            .map_err(|_| bad)?
            .parent()
            .await
            .map_err(|_| bad)?;
    }
    Err("wrong_window")
}

pub async fn screen_rect(access: &AccessibilityConnection, id: &str) -> Result<[i32; 4]> {
    let n = resolve(access, id).await?;
    let bad = "layout_unavailable";
    let a = n
        .object
        .as_accessible_proxy(access.connection())
        .await
        .map_err(|_| bad)?;
    let p = a.proxies().await.map_err(|_| bad)?;
    let component = p.component().await.map_err(|_| bad)?;
    let (screen, local) = tokio::join!(
        component.get_extents(CoordType::Screen),
        component.get_extents(CoordType::Window)
    );
    let (x, y, w, h) = screen.map_err(|_| bad)?;
    // Some toolkits echo client coordinates for Screen on Wayland.
    let (left, top, _, _) = local.map_err(|_| bad)?;
    if (x, y) == (left, top) || (x, y) == (0, 0) {
        return Err(bad);
    }
    Ok([x, y, w, h])
}

pub(crate) async fn dialogs(access: &AccessibilityConnection, pid: u32) -> Result<Vec<String>> {
    let rows = list(
        access,
        &Listing::Windows {
            pid: Some(pid),
            titles: false,
        },
    )
    .await?;
    let Inventory::List {
        items,
        skipped_apps: 0,
    } = rows
    else {
        return Err("incomplete_inventory");
    };
    let mut ids = Vec::new();
    for entry in &items {
        let Entry::Window(w) = entry else { continue };
        let states = w.states.as_deref().unwrap_or_default();
        if !states.contains(&"active") {
            continue;
        }
        if w.role == "dialog"
            || (w.role == "alert"
                && states.contains(&"modal")
                && alert_parent(access, pid, &w.id, &items).await?)
        {
            ids.push(w.id.clone());
        }
    }
    Ok(ids)
}

async fn alert_parent(
    access: &AccessibilityConnection,
    pid: u32,
    id: &str,
    items: &[Entry],
) -> Result<bool> {
    let alert = resolve(access, id).await?.object;
    let parent = alert
        .as_accessible_proxy(access.connection())
        .await
        .map_err(|_| "incomplete_inventory")?
        .parent()
        .await
        .map_err(|_| "incomplete_inventory")?;
    if parent.name() != alert.name() {
        return Ok(false);
    }
    let mut windows = 0;
    for entry in items {
        if let Entry::Window(w) = entry
            && matches!(w.role, "frame" | "window" | "dialog")
        {
            windows += 1;
            if parse_id(&w.id)?.1.as_str() == parent.path_as_str() {
                return Ok(resolve(access, &w.id).await?.object == parent);
            }
        }
    }
    // Some toolkits expose top-level modal alerts as siblings of the frame.
    let roots = app_roots(access, Some(pid)).await?;
    Ok(windows == 1 && roots.iter().any(|(_, app)| app == &parent))
}

#[derive(serde::Serialize)]
pub struct ValuesReceipt {
    pub(crate) values: Vec<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) matched: Option<bool>,
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum NumericDomain {
    Any,
    Rgb8,
}

async fn numbers(
    access: &AccessibilityConnection,
    ids: &[String],
    set: Option<&[f64]>,
    domain: NumericDomain,
) -> Result<Vec<f64>> {
    use futures_util::TryStreamExt;
    stream::iter(0..ids.len())
        .map(|i| async move {
            let node = resolve(access, &ids[i]).await?;
            let proxy = node
                .object
                .as_accessible_proxy(access.connection())
                .await
                .map_err(|_| "stale_id")?;
            let interfaces = proxy.proxies().await.map_err(|_| "stale_id")?;
            let value = interfaces.value().await.map_err(|_| "value_unavailable")?;
            if set.is_some()
                && (node.states.contains(State::ReadOnly)
                    || !node.states.intersects(State::Enabled | State::Sensitive))
            {
                return Err("not_editable");
            }
            if set.is_some() || domain == NumericDomain::Rgb8 {
                let (min, max) = tokio::try_join!(value.minimum_value(), value.maximum_value())
                    .map_err(|_| "value_unavailable")?;
                if domain == NumericDomain::Rgb8 && (min != 0.0 || max != 255.0) {
                    return Err("invalid_rgb_range");
                }
                if set.is_some_and(|v| !v[i].is_finite() || !(min..=max).contains(&v[i])) {
                    return Err("invalid_value");
                }
            }
            let current = value
                .current_value()
                .await
                .ok()
                .filter(|v| v.is_finite())
                .ok_or("value_unavailable")?;
            if domain == NumericDomain::Rgb8 && current != f64::from(current as u8) {
                return Err("invalid_rgb_value");
            }
            Ok(current)
        })
        .buffered(FANOUT)
        .try_collect()
        .await
}

impl DesktopBackend {
    pub(crate) async fn channel_values(
        &self,
        ids: &[String],
        set: Option<&[f64]>,
        domain: NumericDomain,
    ) -> Result<ValuesReceipt> {
        if set.is_some_and(|v| v.len() != ids.len()) {
            return Err("invalid_count");
        }
        let pid = parse_id(ids.first().ok_or("invalid_count")?)?.0;
        let mut paths = std::collections::HashSet::new();
        for id in ids {
            let (owner, path) = parse_id(id)?;
            if owner != pid || !paths.insert(path) {
                return Err("invalid_target");
            }
        }
        let access = self.access().await?;
        let values = numbers(access, ids, set, domain).await?;
        let Some(targets) = set else {
            return Ok(ValuesReceipt {
                values,
                matched: None,
            });
        };
        // Coupled controls can change earlier channels. Read the entire group again.
        for (i, (id, &value)) in ids.iter().zip(targets).enumerate() {
            async {
                crate::input::check_unlocked().await?;
                self.edit(id, Edit::SetValue { value }).await
            }
            .await
            .map_err(|e| if i == 0 { e } else { "outcome_unknown" })?;
        }
        let values = numbers(access, ids, None, domain)
            .await
            .map_err(|_| "outcome_unknown")?;
        Ok(ValuesReceipt {
            matched: Some(values == targets),
            values,
        })
    }
}

impl AccessibilityBackend for DesktopBackend {
    async fn values(&self, ids: &[String], set: Option<&[f64]>) -> Result<ValuesReceipt> {
        self.channel_values(ids, set, NumericDomain::Any).await
    }

    async fn inventory(&self, request: Listing) -> Result<Inventory> {
        list(self.access().await?, &request).await
    }
    async fn search(&self, request: Find) -> Result<Tree> {
        find(self.access().await?, request).await
    }
    async fn cell(&self, id: &str, row: i32, column: i32) -> Result<Cell> {
        cell(self.access().await?, id, row, column).await
    }
    async fn wait_for(&self, id: &str, condition: Condition, ms: u64) -> Result<Match> {
        wait_for(self.access().await?, id, condition, ms).await
    }
    async fn inspect(&self, id: &str) -> Result<Element> {
        let access = self.access().await?;
        let node = resolve(access, id).await?;
        describe(
            access.connection(),
            &node,
            parse_id(id)?.0,
            true,
            false,
            false,
        )
        .await
    }
    async fn read(&self, id: &str, offset: i32, limit: i32) -> Result<Content> {
        let access = self.access().await?;
        let node = resolve(access, id).await?;
        let proxy = node
            .object
            .as_accessible_proxy(access.connection())
            .await
            .map_err(|_| "stale_id")?;
        read_content(
            &proxy.proxies().await.map_err(|_| "stale_id")?,
            offset,
            limit,
        )
        .await
    }
    async fn edit(&self, id: &str, cmd: Edit) -> Result<EditReceipt> {
        let access = self.access().await?;
        let node = resolve(access, id).await?;
        if !node.states.contains(State::Enabled) && !node.states.contains(State::Sensitive) {
            return Err("disabled");
        }
        let proxy = node
            .object
            .as_accessible_proxy(access.connection())
            .await
            .map_err(|_| "stale_id")?;
        let interfaces = proxy.proxies().await.map_err(|_| "stale_id")?;
        let accepted = match cmd {
            Edit::Caret { offset, .. } => {
                let text = interfaces.text().await.map_err(|_| "not_readable")?;
                let count = text
                    .character_count()
                    .await
                    .map_err(|_| "text_unavailable")?;
                if !(0..=count).contains(&offset) {
                    return Err("invalid_offset");
                }
                text.set_caret_offset(offset).await
            }
            Edit::SelectText { start, end, .. } => {
                let text = interfaces.text().await.map_err(|_| "not_readable")?;
                let (count, selections) =
                    tokio::try_join!(text.character_count(), text.get_n_selections())
                        .map_err(|_| "text_unavailable")?;
                if start < 0 || start >= end || end > count {
                    return Err("invalid_offset");
                }
                match selections {
                    0 => text.add_selection(start, end).await,
                    1 => text.set_selection(0, start, end).await,
                    _ => return Err("ambiguous_selection"),
                }
            }
            Edit::SetValue { value, .. } => {
                if node.states.contains(State::ReadOnly) {
                    return Err("not_editable");
                }
                let range = interfaces.value().await.map_err(|_| "value_unavailable")?;
                let (min, max) = tokio::try_join!(range.minimum_value(), range.maximum_value())
                    .map_err(|_| "value_unavailable")?;
                if !value.is_finite() || !(min..=max).contains(&value) {
                    return Err("invalid_value");
                }
                range
                    .set_current_value(value)
                    .await
                    .map_err(|_| "outcome_unknown")?;
                let actual = range
                    .current_value()
                    .await
                    .ok()
                    .filter(|v| v.is_finite())
                    .ok_or("outcome_unknown")?;
                return Ok(EditReceipt::Value {
                    value: actual,
                    matched: actual == value,
                });
            }
            Edit::Act {
                action,
                expect_dialog,
            } => {
                let a = interfaces
                    .action()
                    .await
                    .map_err(|_| "unsupported_action")?;
                let actions = a.get_actions().await.map_err(|_| "stale_id")?;
                let mut matching = actions
                    .iter()
                    .enumerate()
                    .filter(|(_, item)| action.as_ref().is_none_or(|name| item.name == *name));
                let (index, _) = matching.next().ok_or("unsupported_action")?;
                if matching.next().is_some() {
                    return Err("ambiguous_action");
                }
                if expect_dialog {
                    let pid = parse_id(id)?.0;
                    let before = dialogs(access, pid).await?;
                    let mut action = std::pin::pin!(a.do_action(index as i32));
                    let mut pending = true;
                    loop {
                        tokio::select! {
                            accepted=&mut action,if pending=>{
                                if matches!(accepted,Ok(false)){return Err("action_rejected")}
                                pending=false;
                            }
                            _=tokio::time::sleep(Duration::from_millis(80))=>{
                                crate::input::check_unlocked().await?;
                                if let Ok(rows)=dialogs(access,pid).await && let [new]=rows.as_slice() && !before.contains(new){
                                    return Ok(EditReceipt::Dialog{id:new.clone(),verified:true})
                                }
                            }
                        }
                    }
                }
                a.do_action(index as i32).await
            }
            Edit::Focus => {
                let component = interfaces.component().await.map_err(|_| "not_focusable")?;
                component.grab_focus().await
            }
            Edit::Text { value, .. } if node.states.contains(State::Editable) => {
                if !node.states.intersects(State::Showing | State::Focused) {
                    return Err("element_not_showing");
                }
                let editor = interfaces
                    .editable_text()
                    .await
                    .map_err(|_| "not_editable")?;
                editor.set_text_contents(&value).await
            }
            _ => return Err("not_editable"),
        };
        match accepted {
            Ok(true) => Ok(EditReceipt::Accepted { accepted: true }),
            Ok(false) => Err("action_rejected"),
            Err(_) => Err("outcome_unknown"),
        }
    }
}
