pub mod caches;
pub mod devices;
pub mod worktrees;

use crate::config::Config;
use crate::history::History;
use crate::say;
use crate::sizes::{Need, Sizes};
use crate::text::Text;
use crate::types::{Kind, Verdict};
use crate::usage::{References, Usage, Use};
use crate::util::{hash, mounted_inside, real, tilde};

pub struct Context<'a> {
    pub config: &'a Config,
    pub usage: Usage,
    pub history: History,
    pub now: i64,
    pub sizes: Sizes,
    pub warnings: Vec<String>,
    /// When set, only this item is collected: the second look before a delete.
    pub only: Option<String>,
}

impl Context<'_> {
    pub fn wants(&self, id: &str) -> bool {
        self.only.as_deref().is_none_or(|only| only == id)
    }

    pub fn warn(&mut self, message: impl Into<String>) {
        self.warnings.push(message.into());
    }
}

pub fn item_id(kind: Kind, key: &str) -> String {
    format!("{}-{}", kind.name(), &hash(&(key,))[..6])
}

/// Collects reasons and turns them into a verdict: one blocker is enough.
#[derive(Default)]
pub struct Judge {
    blockers: Vec<Text>,
    doubts: Vec<Text>,
}

impl Judge {
    pub fn block(&mut self, when: bool, reason: impl FnOnce() -> Text) {
        if when {
            self.blockers.push(reason());
        }
    }

    pub fn doubt(&mut self, when: bool, reason: impl FnOnce() -> Text) {
        if when {
            self.doubts.push(reason());
        }
    }

    pub fn used(&mut self, by: &Use) {
        self.block(!by.active.is_empty(), || say!("in use by {}", first(&by.active, 3)));
        self.doubt(!by.unknown.is_empty(), || say!("running containers could not be read from {}, so one may be using it", first(&by.unknown, 3)));
    }

    /// A delete would refuse this, so do not offer it.
    pub fn mounts(&mut self, folder: &str) {
        match real(folder).ok_or("it cannot be found".to_string()).and_then(|f| mounted_inside(&f)) {
            Ok(None) => {}
            Ok(Some(at)) => self.blockers.push(say!("another disk is mounted inside it: {}", tilde(&at))),
            Err(e) => self.blockers.push(e.into()),
        }
    }

    pub fn tests(&mut self, busy: &[String]) {
        self.block(!busy.is_empty(), || say!("tests are running: {}", first(busy, 3)));
    }

    pub fn references(&mut self, found: &References) {
        let files: Vec<String> = found.files.iter().map(|f| tilde(f)).collect();
        self.doubt(!files.is_empty(), || say!("named in {}", first(&files, 3)));
        self.doubt(!found.complete, || say!("could not search every folder for scripts that use it"));
    }

    /// How exact the size must be, given what is known so far.
    pub fn need(&self) -> Need {
        match (self.blockers.is_empty(), self.doubts.is_empty()) {
            (false, _) => Need::Any,
            (true, false) => Need::Recent,
            (true, true) => Need::Exact,
        }
    }

    pub fn blocked(&self) -> bool {
        !self.blockers.is_empty()
    }

    pub fn finish(self) -> (Verdict, Vec<Text>) {
        let verdict = match (self.blockers.is_empty(), self.doubts.is_empty()) {
            (false, _) => Verdict::Blocked,
            (true, false) => Verdict::Check,
            (true, true) => Verdict::Ready,
        };
        (verdict, self.blockers.into_iter().chain(self.doubts).collect())
    }
}

pub fn first(list: &[String], count: usize) -> String {
    list[..list.len().min(count)].join(", ")
}

/// A list of facts, for people and for the AI that explains an item.
#[macro_export]
macro_rules! facts {
    ($($key:literal: $value:expr),* $(,)?) => {{
        let mut map = serde_json::Map::new();
        $(map.insert($key.to_string(), serde_json::json!($value));)*
        map
    }};
}
