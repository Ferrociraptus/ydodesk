use crate::{Result, input, wm};
use rmcp::schemars::{self, JsonSchema};
use serde::Deserialize;
#[derive(serde::Serialize)]
pub struct Application {
    id: String,
    name: String,
}
#[derive(serde::Serialize)]
#[serde(untagged)]
pub enum ApplicationReply {
    Bound {
        requested: bool,
        bound: bool,
        id: String,
        pid: u32,
    },
    Focus(wm::VerifiedWindowChange),
    Window {
        id: String,
    },
    Launch {
        requested: bool,
    },
    Catalog {
        items: Vec<Application>,
        truncated: bool,
    },
}
use std::{collections::BTreeMap, env, fs, path::PathBuf, time::Duration};

#[derive(Debug, Clone, Copy, clap::ValueEnum, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Op {
    List,
    Search,
    Launch,
    Wait,
    Focus,
}
#[derive(Debug, clap::Args, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct App {
    /// With launch, wait for a new unique active window of this exact compositor app_id and bind it.
    #[arg(long)]
    bind: Option<String>,
    pub operation: Op,
    /// Search term, exact desktop ID or compositor window ID.
    pub query: Option<String>,
    #[arg(long)]
    pid: Option<u32>,
    /// Window wait in milliseconds (1–60000, default 3000).
    #[arg(long)]
    timeout_ms: Option<u64>,
}

fn entries() -> BTreeMap<String, (String, PathBuf)> {
    let mut roots = Vec::new();
    if let Some(home) = env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
    {
        roots.push(home)
    }
    roots.extend(env::split_paths(
        &env::var_os("XDG_DATA_DIRS").unwrap_or_else(|| "/usr/local/share:/usr/share".into()),
    ));
    let mut apps = BTreeMap::new();
    let mut seen = std::collections::HashSet::new();
    for root in roots.into_iter().filter(|r| r.is_absolute()) {
        let Ok(files) = fs::read_dir(root.join("applications")) else {
            continue;
        };
        for file in files.flatten().take(8192) {
            let path = file.path();
            let Some(id) = path.file_stem().and_then(|v| v.to_str()) else {
                continue;
            };
            if !path.extension().is_some_and(|s| s == "desktop")
                || !seen.insert(id.to_owned())
                || !path
                    .metadata()
                    .is_ok_and(|m| m.is_file() && m.len() <= 262144)
            {
                continue;
            }
            let Ok(data) = fs::read_to_string(&path) else {
                continue;
            };
            let mut fields = std::collections::HashMap::new();
            for line in data
                .lines()
                .skip_while(|l| l.trim() != "[Desktop Entry]")
                .skip(1)
                .take_while(|l| !l.starts_with('['))
            {
                if let Some((k, v)) = line.split_once('=') {
                    fields.insert(k.trim(), v.trim());
                }
            }
            if fields.get("Type") == Some(&"Application")
                && !["Hidden", "NoDisplay"]
                    .iter()
                    .any(|k| fields.get(k) == Some(&"true"))
                && let Some(name) = fields.get("Name")
            {
                apps.insert(id.to_owned(), (name.chars().take(128).collect(), path));
            }
        }
    }
    apps
}
pub async fn execute(q: App, agent: &crate::agent::State) -> Result<ApplicationReply> {
    use Op::*;
    if let Some(app) = &q.bind {
        if !matches!(q.operation, Launch) || app.trim().is_empty() || q.pid.is_some() {
            return Err("invalid_target");
        }
        if !(1..=60000).contains(&q.timeout_ms.unwrap_or(3000)) {
            return Err("invalid_timeout");
        }
        if wm::inventory()
            .await?
            .iter()
            .any(|w| w.app_id.as_ref() == Some(app))
        {
            return Err("ambiguous_window");
        }
    }
    if matches!(q.operation, Launch | Focus) {
        input::check_unlocked().await?;
    }
    if matches!(q.operation, Wait | Focus) {
        let ms = q.timeout_ms.unwrap_or(3000);
        if !(1..=60000).contains(&ms) {
            return Err("invalid_timeout");
        }
        let query = q.query.as_ref().filter(|s| !s.trim().is_empty());
        if q.pid == Some(0) || q.pid.is_some() == query.is_some() {
            return Err("invalid_target");
        }
        let id = tokio::time::timeout(Duration::from_millis(ms), async {
            loop {
                let mut matches = wm::inventory().await?.into_iter().filter(|w| {
                    q.pid.is_some_and(|p| w.pid == Some(p))
                        || query.is_some_and(|s| w.id == *s || w.app_id.as_ref() == Some(s))
                });
                if let Some(row) = matches.next() {
                    if matches.next().is_some() {
                        return Err("ambiguous_window");
                    }
                    return Ok(row.id);
                }
                tokio::time::sleep(Duration::from_millis(80)).await;
            }
        })
        .await
        .map_err(|_| "condition_timeout")??;
        if matches!(q.operation, Focus) {
            input::check_unlocked().await?;
            return Ok(ApplicationReply::Focus(
                wm::DesktopBackendDispatcher::detect()
                    .await?
                    .change(&id, wm::Action::Focus, None)
                    .await?,
            ));
        }
        return Ok(ApplicationReply::Window { id });
    }
    let mut apps = tokio::task::spawn_blocking(entries)
        .await
        .map_err(|_| "app_unavailable")?;
    let query = q.query.unwrap_or_default();
    if matches!(q.operation, Launch) {
        let (_, path) = apps
            .remove(query.trim_end_matches(".desktop"))
            .ok_or("app_not_found")?;
        input::check_unlocked().await?;
        let xwayland = crate::environment::launch_display().await;
        let result = tokio::task::spawn_blocking(move || {
            use std::os::unix::process::CommandExt;
            let mut launcher = std::process::Command::new("gio");
            if let Some((display, authority)) = xwayland {
                launcher
                    .env("DISPLAY", display)
                    .env("XAUTHORITY", authority);
            }
            launcher
                .process_group(0)
                .arg("launch")
                .arg(path)
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .status()
        })
        .await
        .map_err(|_| "outcome_unknown")?
        .map_err(|_| "launcher_unavailable")?;
        if !result.success() {
            return Err("launch_failed");
        }
        if let Some(app) = q.bind {
            return tokio::time::timeout(
                Duration::from_millis(q.timeout_ms.unwrap_or(3000)),
                async {
                    loop {
                        let windows = wm::inventory().await.map_err(|_| "launch_unverified")?;
                        let mut matches = windows
                            .into_iter()
                            .filter(|w| w.app_id.as_ref() == Some(&app));
                        if let Some(w) = matches.next() {
                            if matches.next().is_some() {
                                return Err("launch_ambiguous");
                            }
                            if let Some(pid) =
                                w.pid.filter(|&pid| pid != 0 && w.active == Some(true))
                            {
                                agent
                                    .reviewed(w.id.clone(), pid)
                                    .await
                                    .map_err(|_| "launch_unverified")?;
                                return Ok(ApplicationReply::Bound {
                                    requested: true,
                                    bound: true,
                                    id: w.id,
                                    pid,
                                });
                            }
                        }
                        tokio::time::sleep(Duration::from_millis(80)).await;
                    }
                },
            )
            .await
            .map_err(|_| "launch_unverified")?;
        }
        return Ok(ApplicationReply::Launch { requested: true });
    }
    let query = query.to_lowercase();
    let mut rows: Vec<_> = apps
        .into_iter()
        .filter(|(id, (name, _))| {
            id.to_lowercase().contains(&query) || name.to_lowercase().contains(&query)
        })
        .map(|(id, (name, _))| Application { id, name })
        .take(257)
        .collect();
    let truncated = rows.len() > 256;
    rows.truncate(256);
    Ok(ApplicationReply::Catalog {
        items: rows,
        truncated,
    })
}
