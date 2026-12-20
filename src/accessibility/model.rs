use serde::Serialize;

#[derive(Debug, clap::Args, serde::Deserialize, rmcp::schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
#[serde(deny_unknown_fields)]
pub struct Find {
    pub pid: u32,
    #[arg(long)]
    pub name: Option<String>,
    #[arg(long)]
    pub role: Option<String>,
    #[arg(long)]
    pub state: Option<String>,
    /// Search the subtree of this result ID.
    #[arg(long)]
    pub within: Option<String>,
    /// Match the full, case-sensitive accessible name.
    #[arg(long)]
    #[serde(default)]
    pub exact: bool,
    /// Return only ID, name and role, plus bounds when requested.
    #[arg(from_global)]
    #[serde(default)]
    pub compact: bool,
    /// Include available window-relative rectangles. Requires an unlocked session.
    #[arg(long)]
    #[serde(default)]
    pub bounds: bool,
    /// Wait for a match to appear, from 1 to 4000 ms.
    #[arg(long)]
    pub timeout_ms: Option<u64>,
    /// Return up to 512 matches unless --limit is given.
    #[arg(long)]
    #[serde(default)]
    pub all: bool,
    /// Maximum results (default 12, maximum 512).
    #[arg(long)]
    pub limit: Option<usize>,
}

#[derive(Serialize, PartialEq, Default)]
pub struct Element {
    pub id: String,
    pub role: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pid: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub states: Option<Vec<&'static str>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub window_rect: Option<[i32; 4]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub actions: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub editable: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub readable: Option<Vec<&'static str>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hint_source: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub folded: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub children: Option<Option<i32>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub interfaces: Option<atspi::InterfaceSet>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub caret: Option<Option<i32>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub selections: Option<Option<i32>>,
}

#[derive(Serialize, PartialEq)]
pub struct Tree {
    #[serde(skip)]
    pub partial_reasons: Vec<&'static str>,
    pub items: Vec<Element>,
    pub visited: usize,
    pub skipped: usize,
    pub truncated: bool,
}
impl Tree {
    pub fn partial(&self) -> bool {
        self.truncated || self.skipped != 0
    }
}

#[derive(Serialize, PartialEq)]
pub struct Content {
    #[serde(flatten)]
    pub text: Option<TextPage>,
    #[serde(flatten)]
    pub number: Option<NumericValue>,
}
#[derive(Serialize, PartialEq)]
pub struct TextPage {
    pub text: String,
    pub offset: i32,
    pub characters: i32,
    pub truncated: bool,
}
#[derive(Serialize, PartialEq)]
pub struct NumericValue {
    pub value: f64,
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub step: Option<f64>,
}

#[derive(Serialize)]
pub struct Cell {
    pub rows: i32,
    pub columns: i32,
    pub row: i32,
    pub column: i32,
    pub item: Element,
}

pub enum Listing {
    Apps,
    Windows { pid: Option<u32>, titles: bool },
    Snapshot,
}
#[derive(Serialize)]
#[serde(untagged)]
pub enum Entry {
    App { pid: u32, name: String },
    Window(Box<Element>),
    Activity { pid: u32, active: bool },
}
#[derive(Serialize)]
#[serde(untagged)]
pub enum Inventory {
    Snapshot {
        apps: usize,
        windows: usize,
        active_pids: Vec<u32>,
        skipped_apps: usize,
    },
    List {
        items: Vec<Entry>,
        skipped_apps: usize,
    },
}

pub enum Edit {
    Caret {
        offset: i32,
    },
    SelectText {
        start: i32,
        end: i32,
    },
    SetValue {
        value: f64,
    },
    Act {
        action: Option<String>,
        expect_dialog: bool,
    },
    Focus,
    Text {
        value: String,
    },
}

#[derive(Serialize)]
#[serde(untagged)]
pub enum EditReceipt {
    Accepted { accepted: bool },
    Value { value: f64, matched: bool },
    Dialog { id: String, verified: bool },
}

#[derive(Serialize, Default)]
pub struct Match {
    pub matched: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub partial: Option<bool>,
}
