//! Cheap session checks and opt-in window projections.
use crate::{
    DesktopBackend, Result, accessibility,
    backend::{DesktopResponse, WindowManagementBackend},
    input, wm,
};
use rmcp::schemars::{self, JsonSchema};
use serde::{Deserialize, Serialize, ser::SerializeMap};
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, clap::ValueEnum, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[value(rename_all = "snake_case")]
pub enum Column {
    Id,
    Ref,
    Pid,
    Active,
    Geometry,
    ClientGeometry,
    AppId,
    Title,
    Class,
    Workspace,
    Actions,
}

#[derive(Serialize)]
pub struct Projection {
    backend: &'static str,
    truncated: bool,
    items: Vec<Row>,
}

struct Row {
    fields: std::sync::Arc<[Column]>,
    row: wm::WindowSnapshot,
    reference: Option<String>,
}

impl Serialize for Row {
    fn serialize<S: serde::Serializer>(
        &self,
        serializer: S,
    ) -> std::result::Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(Some(self.fields.len()))?;
        let w = &self.row;
        for field in self.fields.iter() {
            match field {
                Column::Id => map.serialize_entry("id", &w.id)?,
                Column::Ref => map.serialize_entry("ref", &self.reference)?,
                Column::Pid => map.serialize_entry("pid", &w.pid)?,
                Column::Active => map.serialize_entry("active", &w.active)?,
                Column::Geometry => map.serialize_entry("geometry", &w.geometry)?,
                Column::ClientGeometry => {
                    map.serialize_entry("client_geometry", &w.client_geometry)?
                }
                Column::AppId => map.serialize_entry("app_id", &w.app_id)?,
                Column::Title => map.serialize_entry("title", &w.title)?,
                Column::Class => map.serialize_entry("class", &w.class)?,
                Column::Workspace => map.serialize_entry("workspace", &w.workspace)?,
                Column::Actions => map.serialize_entry("actions", &w.actions)?,
            }
        }
        map.end()
    }
}

#[derive(Default, Serialize)]
pub struct Binding {
    pub bound: bool,
    pub window: Option<String>,
    pub pid: Option<u32>,
    pub active: Option<bool>,
}

#[derive(Serialize)]
pub struct Diagnosis {
    pid: u32,
    process_visible: bool,
    windows: Option<usize>,
    atspi: &'static str,
    input: Option<input::SessionStatus>,
}

async fn probe<T>(f: impl Future<Output = T>) -> Option<T> {
    tokio::time::timeout(Duration::from_secs(2), f).await.ok()
}

impl DesktopBackend {
    pub async fn diagnose(&self, pid: u32) -> Result<Diagnosis> {
        if pid == 0 {
            return Err("invalid_target");
        }
        let (windows, atspi, input) = tokio::join!(
            probe(wm::inventory()),
            probe(async { accessibility::app_roots(self.access().await?, Some(pid)).await }),
            probe(input::status())
        );
        Ok(Diagnosis {
            pid,
            process_visible: std::path::Path::new("/proc").join(pid.to_string()).is_dir(),
            windows: windows
                .and_then(Result::ok)
                .map(|w| w.iter().filter(|w| w.pid == Some(pid)).count()),
            atspi: match atspi {
                Some(Ok(_)) => "registered",
                Some(Err(e)) => e,
                None => "timeout",
            },
            input,
        })
    }

    pub async fn project_windows(&self, mut q: wm::Search) -> Result<DesktopResponse> {
        let fields: std::sync::Arc<[Column]> = std::mem::take(&mut q.fields).into();
        if fields.is_empty() {
            return self.search_windows(q).await.map(DesktopResponse::Windows);
        }
        if fields.contains(&Column::Title) && !q.titles {
            return Err("title_requires_titles");
        }
        if fields
            .iter()
            .enumerate()
            .any(|(i, f)| fields[..i].contains(f))
        {
            return Err("invalid_field");
        }
        let list = self.search_windows(q).await?;
        let mut items = Vec::with_capacity(list.items.len());
        for row in list.items {
            let reference = if fields.contains(&Column::Ref) {
                Some(self.agent.window_ref(&row.id).await?)
            } else {
                None
            };
            items.push(Row {
                fields: fields.clone(),
                row,
                reference,
            });
        }
        Ok(DesktopResponse::Projection(Projection {
            backend: list.backend,
            truncated: list.truncated,
            items,
        }))
    }
}
