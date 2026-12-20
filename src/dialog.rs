//! Dialog buttons are chosen by observed ID, never by localized label or key.
use super::*;

#[derive(
    Clone, Debug, clap::ValueEnum, serde::Deserialize, serde::Serialize, rmcp::schemars::JsonSchema,
)]
#[schemars(crate = "rmcp::schemars")]
#[serde(rename_all = "lowercase")]
enum Intent {
    Accept,
    Cancel,
}

#[derive(Debug, clap::Args, serde::Deserialize, rmcp::schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
#[serde(deny_unknown_fields)]
pub(crate) struct Dialog {
    /// Intended outcome. Confirm the button's label before using its ID.
    action: Intent,
    /// ID of the visible button in the current dialog.
    pub id: String,
    /// Optional JSON array of independent postconditions, as for expect.
    #[arg(long, value_parser=parse_checks)]
    pub checks: Option<Checks>,
    /// Verification budget in milliseconds (1–4000, default 1500).
    #[arg(long)]
    timeout_ms: Option<u64>,
}

#[derive(serde::Serialize)]
pub(crate) struct Receipt {
    action: Intent,
    accepted: bool,
    closed: bool,
    matched: bool,
    effect_verified: bool,
}

impl Dialog {
    pub fn validate(&self) -> Result<()> {
        let ms = self.timeout_ms.unwrap_or(1500);
        if !(1..=4000).contains(&ms) {
            return Err("invalid_timeout");
        }
        if let Some(checks) = &self.checks {
            checks.validate(ms)?;
        }
        Ok(())
    }

    pub async fn apply(self, backend: &DesktopBackend) -> Result<Receipt> {
        let access = backend.access().await?;
        let pid = parse_id(&self.id)?.0;
        if let Some(checks) = &self.checks {
            for check in &checks.0 {
                if check.id == self.id || parse_id(&check.id)?.0 != pid {
                    return Err("invalid_target");
                }
                resolve(access, &check.id).await?;
            }
        }

        let active = dialogs(access, pid).await?;
        let dialog = match active.as_slice() {
            [id] => id,
            [] => return Err("dialog_not_found"),
            _ => return Err("ambiguous_dialog"),
        };
        let button = resolve(access, &self.id).await?;
        if button.role != Role::Button || !button.states.contains(State::Showing) {
            return Err("invalid_target");
        }
        let root = resolve(access, dialog).await?.object;
        ensure_descendant(access, &button.object, &root).await?;
        let action = activation(access, &button.object).await?;
        crate::input::check_unlocked().await?;
        if dialogs(access, pid).await? != active {
            return Err("target_lost");
        }
        backend
            .edit(
                &self.id,
                Edit::Act {
                    action: Some(action),
                    expect_dialog: false,
                },
            )
            .await?;

        // A disappearing dialog can retain its accessibility object while hidden.
        let ms = self.timeout_ms.unwrap_or(1500);
        let effect_verified = self.checks.is_some();
        let verify = async {
            loop {
                let windows = list(
                    access,
                    &Listing::Windows {
                        pid: Some(pid),
                        titles: false,
                    },
                )
                .await?;
                if confirmed_closed(windows, dialog) {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(40)).await;
                crate::input::check_unlocked().await?;
            }
            if let Some(checks) = self.checks {
                expect(access, checks, ms).await?;
            }
            Ok::<_, &'static str>(())
        };
        if !matches!(timeout(Duration::from_millis(ms), verify).await, Ok(Ok(()))) {
            return Err("outcome_unknown");
        }
        Ok(Receipt {
            action: self.action,
            accepted: true,
            closed: true,
            matched: true,
            effect_verified,
        })
    }
}

fn confirmed_closed(windows: Inventory, dialog: &str) -> bool {
    let Inventory::List {
        items,
        skipped_apps: 0,
    } = windows
    else {
        return false;
    };
    for entry in items {
        if let Entry::Window(row) = entry
            && row.id == dialog
        {
            return row
                .states
                .is_some_and(|states| !states.contains(&"active") && !states.contains(&"showing"));
        }
    }
    true
}

async fn ensure_descendant(
    access: &AccessibilityConnection,
    button: &Object,
    root: &Object,
) -> Result<()> {
    let mut node = button.clone();
    for _ in 0..32 {
        node = node
            .as_accessible_proxy(access.connection())
            .await
            .map_err(|_| "stale_id")?
            .parent()
            .await
            .map_err(|_| "stale_id")?;
        if node.name() != root.name() {
            break;
        }
        if &node == root {
            return Ok(());
        }
    }
    Err("invalid_target")
}

async fn activation(access: &AccessibilityConnection, button: &Object) -> Result<String> {
    let proxy = button
        .as_accessible_proxy(access.connection())
        .await
        .map_err(|_| "stale_id")?;
    let interfaces = proxy.proxies().await.map_err(|_| "stale_id")?;
    let actions = interfaces
        .action()
        .await
        .map_err(|_| "unsupported_action")?
        .get_actions()
        .await
        .map_err(|_| "stale_id")?;
    let mut candidates = actions.into_iter().filter(|a| {
        matches!(
            a.name.to_ascii_lowercase().as_str(),
            "press" | "click" | "activate"
        )
    });
    let action = candidates.next().ok_or("unsupported_action")?;
    if candidates.next().is_some() {
        return Err("ambiguous_action");
    }
    Ok(action.name)
}
