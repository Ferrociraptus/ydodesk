//! Ordered observations. Pixels always come from one explicitly requested frame.
use crate::{DesktopBackend, Result, backend::AccessibilityBackend};
use futures_util::{StreamExt, TryStreamExt, stream};
use rmcp::schemars::{self, JsonSchema};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase", deny_unknown_fields)]
pub enum Check {
    Cell { id: String, row: i32, column: i32 },
    Pixel([u32; 2]),
    Text(String),
    Value(String),
    Focused(String),
}

#[derive(Debug, Deserialize, JsonSchema, clap::Args)]
#[serde(deny_unknown_fields)]
pub struct Observe {
    /// JSON array of 1–32 checks (text, value, focused, pixel or cell with id, row, column).
    #[arg(value_parser=parse)]
    checks: Checks,
    /// Use one frame from the explicitly selected native provider or authorized stream.
    #[arg(long)]
    #[serde(default)]
    pub screen: bool,
    /// Image file or data URI for pixel coordinates.
    #[arg(long)]
    source: Option<String>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(transparent)]
struct Checks(Vec<Check>);

fn parse(raw: &str) -> Result<Checks> {
    serde_json::from_str(raw).map_err(|_| "invalid_condition")
}

#[derive(Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Reading {
    Cell(crate::accessibility::Content),
    Pixel(String),
    Text(crate::accessibility::TextPage),
    Value(f64),
    Focused(bool),
}

#[derive(Serialize)]
pub struct Report {
    readings: Vec<Reading>,
}

impl Observe {
    pub fn validate(&self) -> Result<()> {
        if !(1..=32).contains(&self.checks.0.len()) {
            return Err("invalid_count");
        }
        let pixels = self.checks.0.iter().any(|c| matches!(c, Check::Pixel(_)));
        if self.screen as usize + self.source.is_some() as usize != pixels as usize {
            return Err("invalid_sample");
        }
        Ok(())
    }

    pub async fn run(self, desktop: &DesktopBackend) -> Result<Report> {
        self.validate()?;
        let Observe {
            source,
            screen,
            checks,
        } = self;
        if checks.0.iter().any(|c| !matches!(c, Check::Pixel(_))) {
            crate::input::check_unlocked().await?;
        }
        let frame = async {
            if let Some(path) = source {
                Ok::<_, &'static str>(Some(
                    tokio::task::spawn_blocking(move || crate::vision::decode(&path, 8192))
                        .await
                        .map_err(|_| "invalid_image")??,
                ))
            } else if screen && crate::capture::native()? {
                Ok(Some(crate::capture::image(None, None).await?))
            } else if screen {
                Ok(Some(desktop.stream.frame().await?))
            } else {
                Ok(None)
            }
        };
        let metadata = stream::iter(0..checks.0.len())
            .map(|i| {
                let check = &checks.0[i];
                async move {
                    let id = match check {
                        Check::Cell { id, row, column } => {
                            let table = desktop.agent.resolve(id).await?;
                            let cell = desktop.cell(&table, *row, *column).await?;
                            let content = desktop.read(&cell.item.id, 0, 256).await?;
                            return Ok(Some(Reading::Cell(content)));
                        }
                        Check::Text(id) | Check::Value(id) | Check::Focused(id) => {
                            desktop.agent.resolve(id).await?
                        }
                        Check::Pixel(_) => return Ok::<_, &'static str>(None),
                    };
                    let result = if matches!(check, Check::Focused(_)) {
                        Reading::Focused(
                            crate::accessibility::focused(desktop.access().await?, &id).await?,
                        )
                    } else {
                        let content = desktop.read(&id, 0, 256).await?;
                        if matches!(check, Check::Text(_)) {
                            Reading::Text(content.text.ok_or("not_readable")?)
                        } else {
                            Reading::Value(content.number.ok_or("value_unavailable")?.value)
                        }
                    };
                    Ok(Some(result))
                }
            })
            .buffered(8)
            .try_collect::<Vec<_>>();
        // Finish the frame even on metadata errors so the grant returns to the session.
        let (image, results) = tokio::join!(frame, metadata);
        let image = image?;
        let mut readings = Vec::new();
        for (check, result) in checks.0.into_iter().zip(results?) {
            if let Check::Pixel([x, y]) = check {
                let [r, g, b] = image
                    .as_ref()
                    .and_then(|i| i.get_pixel_checked(x, y))
                    .ok_or("invalid_region")?
                    .0;
                readings.push(Reading::Pixel(format!("#{r:02X}{g:02X}{b:02X}")));
            } else if let Some(value) = result {
                readings.push(value);
            }
        }
        Ok(Report { readings })
    }
}
