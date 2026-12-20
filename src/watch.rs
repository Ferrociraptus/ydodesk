use crate::{
    DesktopBackend, Result, accessibility, agent, backend::AccessibilityBackend, input, wm,
};
use accessibility::Match;
use futures_util::StreamExt;
use rmcp::schemars::{self, JsonSchema};
use serde::Deserialize;
#[derive(PartialEq)]
enum Observation {
    Tree(accessibility::Tree),
    Element(Box<accessibility::Element>, Option<accessibility::Content>),
}
use tokio::time::{Duration, Instant, timeout};

#[derive(Debug, Default, clap::Args, Deserialize, JsonSchema)]
pub struct Watch {
    #[arg(long)]
    pub pid: Option<u32>,
    #[arg(long)]
    #[serde(default)]
    dialog: bool,
    #[arg(long)]
    #[serde(default)]
    appeared: bool,
    #[arg(long)]
    role: Option<String>,
    #[arg(long)]
    name: Option<String>,
    #[arg(long)]
    changed: Option<String>,
    #[arg(long)]
    closed: Option<String>,
    #[arg(long)]
    window_active: Option<String>,
    /// Quiet interval in milliseconds for the selected application.
    #[arg(long)]
    idle: Option<u64>,
}
impl Watch {
    pub fn enabled(&self) -> bool {
        self.pid.is_some() || self.role.is_some() || self.name.is_some() || self.count() > 0
    }
    fn count(&self) -> usize {
        [
            self.dialog,
            self.appeared,
            self.changed.is_some(),
            self.closed.is_some(),
            self.window_active.is_some(),
            self.idle.is_some(),
        ]
        .into_iter()
        .filter(|x| *x)
        .count()
    }
    pub fn reference(&mut self) -> Option<&mut String> {
        self.changed
            .as_mut()
            .or(self.closed.as_mut())
            .or(self.window_active.as_mut())
    }
}
impl DesktopBackend {
    pub async fn watch(&self, q: Watch, ms: u64) -> Result<Match> {
        if q.count() != 1 || !(1..=10000).contains(&ms) || q.idle.is_some_and(|v| v == 0 || v > ms)
        {
            return Err("invalid_condition");
        }
        let observe = async {
            let matched = Match {
                matched: true,
                ..Default::default()
            };
            if let Some(id) = q.window_active {
                wm::wait_window(&id, false).await?;
                return Ok(matched);
            }
            if let Some(id) = &q.closed
                && !id.starts_with(|c: char| c.is_ascii_digit())
            {
                wm::wait_window(id, true).await?;
                return Ok(matched);
            }
            let a = self.access().await?;
            let mut events = self
                .events
                .get_or_init(|| async {
                    let _ = a.register_event::<atspi::events::ObjectEvents>().await;
                    let _ = a.register_event::<atspi::events::WindowEvents>().await;
                    // Drain continuously. A bounded message stream left unread during a
                    // large traversal can stall the accessibility connection.
                    let mut stream = zbus::MessageStream::from(a.connection());
                    let (tx, rx) = tokio::sync::watch::channel(());
                    tokio::spawn(async move {
                        loop {
                            tokio::select! {
                                _=tx.closed()=>break,
                                msg=stream.next()=>{
                                    let Some(Ok(msg))=msg else{break};
                                    if msg.message_type()==zbus::message::Type::Signal{
                                        tx.send_replace(());
                                    }
                                }
                            }
                        }
                    });
                    rx
                })
                .await
                .clone();
            events.borrow_and_update();
            let pid = match (q.pid, &q.changed, &q.closed) {
                (Some(p), _, _) => p,
                (_, Some(s), _) | (_, _, Some(s)) => s
                    .split(':')
                    .next()
                    .unwrap()
                    .parse()
                    .map_err(|_| "invalid_id")?,
                _ => agent::active().await?.pid.ok_or("pid_unavailable")?,
            };
            let mut previous = None;
            let mut since = Instant::now();
            let mut pinned = None;
            loop {
                input::check_unlocked().await?;
                let current = if let Some(id) = &q.changed {
                    let node = self.inspect(id).await?;
                    let content = if node.readable.is_some() {
                        Some(self.read(id, 0, 4096).await?)
                    } else {
                        None
                    };
                    Observation::Element(Box::new(node), content)
                } else {
                    let cmd = accessibility::Find {
                        pid,
                        name: q.name.clone(),
                        role: if q.dialog {
                            Some("dialog".into())
                        } else {
                            q.role.clone()
                        },
                        state: q.dialog.then(|| "showing".into()),
                        all: false,
                        within: None,
                        exact: q.name.is_some(),
                        compact: q.idle.is_none(),
                        bounds: false,
                        timeout_ms: None,
                        limit: Some(50),
                    };
                    if q.dialog {
                        let dialogs = accessibility::dialogs(a, pid).await?;
                        if let [id] = dialogs.as_slice() {
                            let row = self.inspect(id).await?;
                            if row.role == "alert" && (q.name.is_none() || q.name == row.name) {
                                return Ok(Match {
                                    id: Some(id.clone()),
                                    ..matched
                                });
                            }
                        }
                    }
                    let found = accessibility::find_once(a, &cmd, &mut pinned, false).await?;
                    if q.dialog || q.appeared {
                        if let Some(row) = found.items.first() {
                            return Ok(Match {
                                id: Some(row.id.clone()),
                                ..matched
                            });
                        }
                    } else if let Some(id) = &q.closed
                        && !found.partial()
                        && !found.items.iter().any(|r| r.id == *id)
                    {
                        return Ok(matched);
                    }
                    Observation::Tree(found)
                };
                if Some(&current) != previous.as_ref() {
                    if q.changed.is_some() && previous.is_some() {
                        return Ok(matched);
                    }
                    previous = Some(current);
                    since = Instant::now();
                }
                if q.idle
                    .is_some_and(|v| since.elapsed() >= Duration::from_millis(v))
                {
                    return Ok(Match {
                        partial: Some(
                            matches!(&previous,Some(Observation::Tree(t)) if t.partial()),
                        ),
                        ..matched
                    });
                }
                match timeout(Duration::from_millis(100), events.changed()).await {
                    Ok(Ok(())) => tokio::time::sleep(Duration::from_millis(20)).await,
                    Ok(Err(_)) => tokio::time::sleep(Duration::from_millis(100)).await,
                    Err(_) => (),
                }
            }
        };
        timeout(Duration::from_millis(ms), observe)
            .await
            .map_err(|_| "condition_timeout")?
    }
}
