//! Remembers sizes between scans. Measuring reads every file, so it is almost all of the work.

use crate::events;
use crate::measure::{Measurement, measure};
use crate::util::{DAY, exists, hash, is_inside, now, read_json, real, write_private};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::MetadataExt;
use std::time::Duration;

/// Deleting or making a clone elsewhere changes how much of a folder is shared without any change
/// inside it, so a remembered size is not trusted for longer than this.
const MAX_AGE: i64 = 7 * DAY;

/// What the caller knows about an item before its size.
#[derive(Clone, Copy, PartialEq)]
pub enum Need {
    /// It may be offered as safe to delete, so the size must be right.
    Exact,
    /// It needs a person anyway. A size from the last day will do.
    Recent,
    /// It is in use and cannot be deleted. Any size will do.
    Any,
}

#[derive(Clone, Serialize, Deserialize)]
struct Known {
    min: i64,
    max: i64,
    newest: i64,
    /// The folder itself: another one moved to the same path is not the one that was measured.
    inode: u64,
    at: i64,
    /// What lay directly in it.
    top: String,
    /// Something inside changed since.
    #[serde(default)]
    stale: bool,
}

/// Raise this when what is remembered about worktrees, or what it means, changes.
const VERSION: u32 = 4;

#[derive(Default, Serialize, Deserialize)]
struct Saved {
    #[serde(default)]
    version: u32,
    log: String,
    device: u64,
    since: u64,
    folders: BTreeMap<String, Known>,
    #[serde(default)]
    trees: BTreeMap<String, KnownTree>,
}

/// What git said about a worktree. Asking reads every file it tracks.
#[derive(Clone, Default, PartialEq, Debug, Serialize, Deserialize)]
pub struct Tree {
    /// Uncommitted files, as `git status` lists them.
    pub work: Vec<String>,
    /// Leftovers from tools.
    pub noise: Vec<String>,
    /// Ignored files that nothing would bring back.
    pub ignored: Vec<String>,
    /// Files whose edits git is told to hide.
    pub hidden: usize,
    pub submodules: usize,
    /// Other worktrees inside this one.
    #[serde(default)]
    pub nested: Vec<String>,
    /// Size and time of each file above.
    pub marks: String,
}

#[derive(Serialize, Deserialize)]
struct KnownTree {
    /// The commit and index it was read with.
    key: String,
    at: i64,
    top: String,
    tree: Tree,
}

/// The entries directly in a folder. File watchers drop marker files there and take them away again,
/// which macOS reports as a change of the folder although nothing in it is different.
pub fn top(folder: &str) -> String {
    let entries = std::fs::read_dir(folder).into_iter().flatten().flatten();
    let mut found: Vec<_> = entries
        .filter(|e| !e.file_name().as_bytes().starts_with(b".watchman-cookie-"))
        .map(|e| {
            // Files also with the time of any change, as the check before a delete looks at it.
            let about = e.metadata().map(|m| {
                let changed = if m.is_dir() { (0, 0) } else { (m.ctime(), m.ctime_nsec()) };
                (m.ino(), m.len(), m.mtime(), m.mtime_nsec(), changed)
            });
            (e.file_name().into_encoded_bytes(), about.ok())
        })
        .collect();
    found.sort_unstable();
    hash(&found)
}

pub enum Sizes {
    /// Remembers in the given file.
    Remembered { file: String, saved: Box<SavedSizes>, threads: usize },
    /// Always measures.
    Fresh { threads: usize },
    /// Never measures: for a second look at items whose size does not matter.
    Skipped,
}

pub struct SavedSizes {
    saved: Saved,
    pub reused: usize,
    pub measured: usize,
    pub trees_read: usize,
}

impl Sizes {
    pub fn remembered(file: String, threads: usize) -> Sizes {
        let mut saved: Saved = if exists(&file) { read_json(&file).unwrap_or_default() } else { Saved::default() };
        let device = std::fs::metadata(crate::util::HOME.as_str()).map(|m| m.dev()).unwrap_or(0);
        let log = events::log_of(device as i32).unwrap_or_default();
        // Taken before anything is measured, so a change during the scan is seen next time.
        let next = events::current();
        let other_log = saved.log != log || saved.device != device || log.is_empty();
        if other_log {
            saved.folders.clear();
        }
        if other_log || saved.version != VERSION {
            saved.trees.clear();
        }
        saved.folders.retain(|path, _| exists(path));
        saved.trees.retain(|path, _| exists(path));
        let folders = saved.folders.iter().filter(|(_, k)| !k.stale).map(|(p, _)| p);
        let paths: BTreeSet<String> = folders.chain(saved.trees.keys()).cloned().collect();
        let paths: Vec<String> = paths.into_iter().collect();
        let since = saved.since;
        let mut touched = BTreeSet::new();
        let Saved { folders, trees, .. } = &mut saved;
        let complete = events::changed_since(&paths, since, Duration::from_secs(20), |changed, deep| {
            if !deep && (folders.contains_key(changed) || trees.contains_key(changed)) {
                touched.insert(changed.to_string());
            }
            mark(folders, changed, deep);
            trees.retain(|path, _| !affects(changed, deep, path));
        });
        for path in touched {
            let now = top(&path);
            if let Some(known) = folders.get_mut(&path) {
                known.stale |= known.top != now;
            }
            trees.retain(|tree, known| *tree != path || known.top == now);
        }
        if !complete {
            saved.folders.values_mut().for_each(|k| k.stale = true);
            saved.trees.clear();
        }
        (saved.version, saved.log, saved.device, saved.since) = (VERSION, log, device, next);
        Sizes::Remembered { file, saved: Box::new(SavedSizes { saved, reused: 0, measured: 0, trees_read: 0 }), threads }
    }

    /// When something in the folder changed after it was last measured: that time. The folder was used since.
    pub fn changed_after(&self, folder: &str) -> Option<i64> {
        let Sizes::Remembered { saved, .. } = self else { return None };
        let known = saved.saved.folders.get(&real(folder)?)?;
        known.stale.then_some(known.at)
    }

    pub fn of(&mut self, folder: &str, need: Need) -> Measurement {
        match self {
            Sizes::Skipped => Measurement::default(),
            Sizes::Fresh { threads } => measure(folder, *threads),
            Sizes::Remembered { saved, threads, .. } => saved.of(folder, need, *threads),
        }
    }

    /// What git said last time, if nothing in the worktree changed since. `key` covers what lives elsewhere.
    pub fn tree(&self, folder: &str, key: &str) -> Option<Tree> {
        let Sizes::Remembered { saved, .. } = self else { return None };
        let known = saved.saved.trees.get(&real(folder)?)?;
        (known.key == key && now() - known.at < MAX_AGE).then(|| known.tree.clone())
    }

    /// `tree_top` is from before git looked, so a change meanwhile is not lost.
    pub fn remember_tree(&mut self, folder: &str, key: String, tree_top: String, tree: &Tree) {
        if let (Sizes::Remembered { saved, .. }, Some(path)) = (self, real(folder))
            // Only the change log of this volume was asked.
            && std::fs::metadata(&path).is_ok_and(|m| m.dev() == saved.saved.device)
        {
            saved.trees_read += 1;
            saved.saved.trees.insert(path, KnownTree { key, at: now(), top: tree_top, tree: tree.clone() });
        }
    }

    pub fn save(self) -> crate::util::Result<()> {
        let Sizes::Remembered { file, saved, .. } = self else { return Ok(()) };
        write_private(&file, &serde_json::to_vec(&saved.saved).map_err(|e| e.to_string())?)
    }
}

/// A change right above a folder can only replace the folder itself, which its inode shows, unless
/// macOS says to look at everything below. A change of the folder's own entries is looked at later.
fn affects(changed: &str, deep: bool, folder: &str) -> bool {
    if deep { is_inside(changed, folder) || is_inside(folder, changed) } else { changed != folder && is_inside(changed, folder) }
}

fn mark(folders: &mut BTreeMap<String, Known>, changed: &str, deep: bool) {
    for (path, known) in folders.iter_mut() {
        known.stale |= affects(changed, deep, path);
    }
}

impl SavedSizes {
    fn of(&mut self, folder: &str, need: Need, threads: usize) -> Measurement {
        // macOS reports changes by real path.
        let path = real(folder).unwrap_or_else(|| folder.to_string());
        let about = std::fs::symlink_metadata(&path).ok();
        let inode = about.as_ref().map_or(0, |m| m.ino());
        if let Some(k) = self.saved.folders.get(&path).filter(|k| k.inode == inode) {
            let age = now() - k.at;
            let good = match need {
                Need::Exact => !k.stale && age < MAX_AGE,
                Need::Recent => age < if k.stale { DAY } else { MAX_AGE },
                Need::Any => true,
            };
            if good {
                self.reused += 1;
                let as_of = k.stale.then_some(k.at);
                return Measurement { min: Some(k.min), max: k.max, newest: k.newest, unreadable: 0, as_of };
            }
        }
        let before = top(&path);
        let size = measure(&path, threads);
        self.measured += 1;
        match size.min {
            Some(min) if size.unreadable == 0 && about.is_some_and(|m| m.dev() == self.saved.device) => {
                let known = Known { min, max: size.max, newest: size.newest, inode, at: now(), top: before, stale: false };
                self.saved.folders.insert(path, known);
            }
            _ => drop(self.saved.folders.remove(&path)),
        }
        size
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_change_marks_what_it_can_affect() {
        let known = || Known { min: 1, max: 1, newest: 0, inode: 1, at: 0, top: String::new(), stale: false };
        let mut folders: BTreeMap<_, _> = ["/a/b", "/a/bc", "/x"].map(|p| (p.to_string(), known())).into();
        mark(&mut folders, "/a/b/deep", false);
        mark(&mut folders, "/a", false);
        assert_eq!(folders.values().map(|k| k.stale).collect::<Vec<_>>(), [true, false, false]);
        mark(&mut folders, "/a", true);
        assert_eq!(folders.values().map(|k| k.stale).collect::<Vec<_>>(), [true, true, false]);
    }
}
