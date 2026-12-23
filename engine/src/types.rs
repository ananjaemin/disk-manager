use crate::text::Text;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Cache,
    Model,
    Worktree,
    Simulator,
    Runtime,
    Emulator,
}

impl Kind {
    pub const ALL: [Kind; 6] = [Kind::Cache, Kind::Model, Kind::Worktree, Kind::Simulator, Kind::Runtime, Kind::Emulator];

    pub fn name(self) -> &'static str {
        match self {
            Kind::Cache => "cache",
            Kind::Model => "model",
            Kind::Worktree => "worktree",
            Kind::Simulator => "simulator",
            Kind::Runtime => "runtime",
            Kind::Emulator => "emulator",
        }
    }
}

/// `Ready`: safe to offer. `Check`: a person should read the reasons. `Blocked`: never deleted.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Verdict {
    Ready,
    Check,
    Blocked,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Size {
    /// Freed for certain: blocks no other file shares. None when it was not measured.
    pub min: Option<i64>,
    /// Freed at most: what `du` reports.
    pub max: i64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Activity {
    pub at: String,
    pub source: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub source: String,
    pub title: String,
    pub at: Option<String>,
    /// Session file, thread id or URL to read for more detail.
    #[serde(rename = "ref")]
    pub reference: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub live: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub open: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum Action {
    RemovePath { path: String, root: String },
    Worktree { path: String, repo: String },
    Simulator { udid: String },
    Runtime { id: String },
    Emulator { path: String, ini: String },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    pub id: String,
    pub kind: Kind,
    /// Items a person decides about together: `build`, `orphan-build`, `download`, `leftover`, or the kind.
    #[serde(default)]
    pub group: String,
    pub name: String,
    pub path: Option<String>,
    pub size: Size,
    pub what: Text,
    pub last_activity: Option<Activity>,
    pub verdict: Verdict,
    /// Why the verdict is not `ready`. Empty when it is.
    pub reasons: Vec<Text>,
    /// What it takes to get it back.
    pub recovery: Text,
    /// Things that would be gone for good.
    pub loses: Vec<String>,
    pub history: Vec<HistoryEntry>,
    pub facts: Map<String, Value>,
    /// Changes when the item changes, so a stale confirmation is refused.
    pub fingerprint: String,
    pub action: Action,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Plan {
    pub id: String,
    pub host: String,
    /// Such as `M1 Pro`: what people call it.
    #[serde(default)]
    pub chip: String,
    /// Which Mac this is, so a plan is never used on another one.
    pub machine: String,
    pub created_at: String,
    pub free: i64,
    pub total: i64,
    pub items: Vec<Item>,
    pub warnings: Vec<String>,
}
