use crate::{Command, Desktop, Result, accessibility, agent, input, wm};
use futures_util::StreamExt;
use rmcp::schemars::{self, JsonSchema};
use serde::Deserialize;
use serde_json::{Value, json};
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
impl Desktop {
    pub async fn watch(&self, q: Watch, ms: u64) -> Result<Value> {
        if q.count() != 1 || !(1..=10000).contains(&ms) || q.idle.is_some_and(|v| v == 0 || v > ms)
        {
            return Err("invalid_condition");
        }
        let observe = async {
            let matched = json!({"matched":true});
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
                _ => agent::active().await?["pid"]
                    .as_u64()
                    .ok_or("pid_unavailable")? as u32,
            };
            let mut previous = Value::Null;
            let mut since = Instant::now();
            let mut pinned = None;
            loop {
                input::check_unlocked().await?;
                let current = if let Some(id) = &q.changed {
                    let mut node =
                        accessibility::execute(a, Command::Inspect { id: id.clone() }).await?;
                    if node["readable"].is_array() {
                        node["content"] = accessibility::execute(
                            a,
                            Command::Read {
                                id: id.clone(),
                                offset: None,
                                limit: Some(4096),
                            },
                        )
                        .await?;
                    }
                    node
                } else {
                    let cmd = Command::Find {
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
                    let found = accessibility::find_once(a, &cmd, &mut pinned, false).await?;
                    if q.dialog || q.appeared {
                        if let Some(row) = found["items"].as_array().and_then(|v| v.first()) {
                            return Ok(json!({"matched":true,"id":row["id"]}));
                        }
                    } else if let Some(id) = &q.closed
                        && found["truncated"] == false
                        && found["skipped"] == 0
                        && !found["items"]
                            .as_array()
                            .unwrap()
                            .iter()
                            .any(|r| r["id"] == *id)
                    {
                        return Ok(matched);
                    }
                    found
                };
                if current != previous {
                    if q.changed.is_some() && !previous.is_null() {
                        return Ok(matched);
                    }
                    previous = current;
                    since = Instant::now();
                }
                if q.idle
                    .is_some_and(|v| since.elapsed() >= Duration::from_millis(v))
                {
                    return Ok(
                        json!({"matched":true,"partial":previous["truncated"]==true||previous["skipped"]!=0}),
                    );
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
