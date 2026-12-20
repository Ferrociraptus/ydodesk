//! Domain types shared by the compositor adapters and the desktop facade.
use super::Action;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Axis {
    X,
    Y,
    Width,
    Height,
}

#[derive(
    Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Serialize, Deserialize, clap::ValueEnum,
)]
#[serde(rename_all = "snake_case")]
#[value(rename_all = "snake_case")]
pub enum WindowProperty {
    Above,
    Below,
    SkipTaskbar,
    SkipPager,
    Fullscreen,
    Shaded,
    DemandsAttention,
    NoBorder,
    Minimized,
    Maximized,
    MaximizedHorz,
    MaximizedVert,
    AllWorkspaces,
}

#[derive(Clone, Debug, Serialize)]
#[serde(untagged)]
pub enum WindowPatch {
    Geometry(BTreeMap<Axis, i64>),
    Properties(BTreeMap<WindowProperty, bool>),
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Rectangle {
    #[serde(deserialize_with = "logical_pixel")]
    pub x: i64,
    #[serde(deserialize_with = "logical_pixel")]
    pub y: i64,
    #[serde(deserialize_with = "logical_pixel")]
    pub width: i64,
    #[serde(deserialize_with = "logical_pixel")]
    pub height: i64,
}

fn logical_pixel<'de, D: serde::Deserializer<'de>>(d: D) -> Result<i64, D::Error> {
    let n = f64::deserialize(d)?.round();
    if !(f64::from(i32::MIN)..=f64::from(i32::MAX)).contains(&n) {
        return Err(serde::de::Error::custom("invalid logical coordinate"));
    }
    Ok(n as i64)
}

impl Rectangle {
    pub fn coordinate(&self, axis: Axis) -> i64 {
        match axis {
            Axis::X => self.x,
            Axis::Y => self.y,
            Axis::Width => self.width,
            Axis::Height => self.height,
        }
    }
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct WindowSnapshot {
    pub id: String,
    #[serde(default)]
    pub actions: Vec<Action>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pid: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub app_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub class: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub class_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub workspace: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub active: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub topmost: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub minimized: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub maximized: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fullscreen: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub geometry: Option<Rectangle>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub client_geometry: Option<Rectangle>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub screen: Option<Rectangle>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub properties: BTreeMap<WindowProperty, bool>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct WindowInventory {
    #[serde(skip_deserializing)]
    pub backend: &'static str,
    pub items: Vec<WindowSnapshot>,
    #[serde(default)]
    pub truncated: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub protocol: Option<String>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct WorkspaceInventory {
    #[serde(skip_deserializing)]
    pub backend: &'static str,
    pub count: usize,
    pub current: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub active: Option<Vec<u32>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub can_activate: Option<Vec<u32>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub numbers: Option<Vec<Option<u32>>>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct PointerPosition {
    #[serde(skip_deserializing)]
    pub backend: &'static str,
    #[serde(serialize_with = "pointer_coordinate")]
    pub x: f64,
    #[serde(serialize_with = "pointer_coordinate")]
    pub y: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub screen: Option<i32>,
    pub id: Option<String>,
}

fn pointer_coordinate<S: serde::Serializer>(n: &f64, serializer: S) -> Result<S::Ok, S::Error> {
    if n.fract() == 0.0 && n.abs() <= f64::from(i32::MAX) {
        serializer.serialize_i64(*n as i64)
    } else {
        serializer.serialize_f64(*n)
    }
}

#[derive(Debug, Serialize)]
pub struct VerifiedWindowChange {
    pub backend: &'static str,
    pub verified: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub applied: Option<WindowPatch>,
}

pub(super) enum CompositorRequest {
    List {
        titles: bool,
    },
    Pointer,
    Lock,
    Workspaces,
    Switch(u32),
    Change {
        id: String,
        action: Action,
        workspace: Option<u32>,
    },
    Patch {
        id: String,
        patch: WindowPatch,
    },
}

pub(super) enum CompositorResponse {
    Windows(WindowInventory),
    Workspaces(WorkspaceInventory),
    Pointer(PointerPosition),
    Lock(Option<bool>),
    Accepted,
}
