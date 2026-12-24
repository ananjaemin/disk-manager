use crate::collect::worktrees::{changed_file, changes, git};
use crate::config::Config;
use crate::process::cmd;
use crate::say;
use crate::scan::{machine, recheck};
use crate::store::{LogEntry, log, pretty};
use crate::text::{Text, join};
use crate::types::{Action, Item, Kind, Plan, Verdict};
use crate::util::{DAY, HOME, Result, disk_space, exists, is_inside, iso, mounted_inside, now, parent, parse_iso, real, write_private};
use serde::Serialize;
use std::collections::HashSet;
use std::fs;
use std::path::{Component, Path};

#[derive(Clone, Debug, Serialize)]
pub struct Outcome {
    pub id: String,
    pub name: String,
    /// `deleted`, `skipped` or `failed`.
    pub status: &'static str,
    pub detail: Text,
    /// What about the item was against it.
    pub reasons: Vec<Text>,
    pub backup: Option<String>,
}

/// Why an item is left alone.
#[derive(Clone, Debug, PartialEq)]
pub struct Refusal {
    pub why: Text,
    pub reasons: Vec<Text>,
}

impl From<Text> for Refusal {
    fn from(why: Text) -> Refusal {
        Refusal { why, reasons: vec![] }
    }
}

impl std::fmt::Display for Refusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}{}{}", self.why, if self.reasons.is_empty() { "" } else { ": " }, join(&self.reasons))
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct Cleaned {
    pub outcomes: Vec<Outcome>,
    pub before: i64,
    pub after: i64,
}

pub fn needs_discard(item: &Item) -> bool {
    item.kind == Kind::Worktree && !item.loses.is_empty()
}

/// Reasons to refuse a confirmed item, from the plan alone.
pub fn refuse(plan: &Plan, item: &Item, discard: bool) -> Option<Refusal> {
    // A time that cannot be read, or lies in the future, proves nothing about how old the scan is.
    let age = parse_iso(&plan.created_at).map(|at| now() - at);
    if age.is_none_or(|age| !(-60_000..=DAY).contains(&age)) {
        return Some(say!("the scan is more than a day old: scan again").into());
    }
    if item.verdict == Verdict::Blocked {
        return Some(Refusal { why: say!("blocked"), reasons: item.reasons.clone() });
    }
    if needs_discard(item) && !discard {
        return Some(say!("it holds work that is saved nowhere else ({} file(s)): confirm it alone with --discard", item.loses.len()).into());
    }
    None
}

fn without_numbers(reason: &str) -> String {
    let mut out = String::with_capacity(reason.len());
    for c in reason.chars() {
        match c {
            '0'..='9' if out.ends_with('#') => {}
            '0'..='9' => out.push('#'),
            _ => out.push(c),
        }
    }
    out
}

/// Reasons to refuse after the second look.
pub fn changed(before: &Item, after: Option<&Item>) -> Option<Refusal> {
    let Some(after) = after else { return Some(say!("it could not be checked again, or it is already gone").into()) };
    if after.verdict == Verdict::Blocked {
        return Some(Refusal { why: say!("blocked"), reasons: after.reasons.clone() });
    }
    if after.fingerprint != before.fingerprint || after.action != before.action {
        return Some(say!("it changed after you saw it: scan again").into());
    }
    // Counts and days move on their own; the fingerprint covers what they count.
    let known: HashSet<String> = before.reasons.iter().map(|r| without_numbers(&r.to_string())).collect();
    let fresh: Vec<Text> = after.reasons.iter().filter(|r| !known.contains(&without_numbers(&r.to_string()))).cloned().collect();
    (!fresh.is_empty()).then(|| Refusal { why: say!("new since the scan"), reasons: fresh })
}

/// The last guard before `rm`: a real folder, strictly inside its known parent, inside the home or temp folder.
pub fn assert_removable(target: &str, root: &str) -> Result<()> {
    let plain = Path::new(target).components().all(|c| matches!(c, Component::RootDir | Component::Normal(_)));
    if !target.starts_with('/') || !plain || target.contains("//") || target.contains("/./") || target.ends_with(['/', '.']) {
        return Err(format!("not a plain absolute path: {target}"));
    }
    if !fs::symlink_metadata(target).map_err(|e| format!("{target}: {e}"))?.is_dir() {
        return Err(format!("not a folder: {target}"));
    }
    if real(target).as_deref() != Some(target) {
        return Err(format!("reached through a symlink: {target}"));
    }
    if target == root || !is_inside(target, root) {
        return Err(format!("outside {root}: {target}"));
    }
    refuse_mounts(target)?;
    let home = real(&HOME).ok_or("the home folder is missing")?;
    let deep = target.strip_prefix(&format!("{home}/")).is_some_and(|rest| rest.contains('/'));
    if !deep && !target.starts_with("/private/var/folders/") {
        return Err(format!("not in the home or temp folder: {target}"));
    }
    Ok(())
}

/// Another disk mounted inside the folder is not part of it, but a delete would empty it.
fn refuse_mounts(target: &str) -> Result<()> {
    match mounted_inside(target)? {
        Some(at) => Err(format!("another disk is mounted inside it: {at}")),
        None => Ok(()),
    }
}

fn remove_folder(target: &str, root: &str) -> Result<()> {
    assert_removable(target, root)?;
    let (ended, _) = cmd("/bin/rm", &["-rfx", "--", target]).minutes(30).output();
    if exists(target) {
        return Err(format!("part of it is left: {}", ended.stderr.trim().lines().next().unwrap_or("no reason given")));
    }
    Ok(())
}

/// Saves everything git could not bring back, and proves the copy is readable.
pub fn back_up(item: &Item, cwd: &str, folder: &str) -> Result<()> {
    write_private(&format!("{folder}/item.json"), &pretty(item)?)?;
    // The user's diff settings can print something that is not a patch.
    for (name, staged) in [("changes.patch", None), ("staged.patch", Some("--cached"))] {
        let output = format!("--output={folder}/{name}");
        let mut args = vec!["diff", "--binary", "--no-ext-diff", "--no-textconv", "--no-color"];
        args.extend(staged);
        args.extend([output.as_str(), "HEAD"]);
        git(cwd, &args).minutes(10).must()?;
    }
    // Whole files too: a patch passes through git filters, which can drop lines.
    let mut files = Vec::new();
    for line in &item.loses {
        let file = line.strip_prefix("ignored: ").unwrap_or_else(|| changed_file(line));
        if exists(&format!("{cwd}/{file}")) {
            files.extend([b"./", file.as_bytes(), b"\0"].concat());
        }
    }
    if files.is_empty() {
        return Ok(());
    }
    let (list, archive) = (format!("{folder}/files.txt"), format!("{folder}/files.tar.gz"));
    write_private(&list, &files)?;
    cmd("/usr/bin/tar", &["-czf", &archive, "-C", cwd, "--null", "-T", &list]).minutes(30).must()?;
    cmd("/usr/bin/tar", &["-tzf", &archive]).minutes(30).must_split(b'\n', |_| ())
}

/// Amended, rebased or detached commits live only in the worktree's own log and refs. Refs in the main
/// repository keep them after it is gone.
fn keep_loose_commits(cwd: &str, repo: &str) -> Result<()> {
    let lines = |cwd: &str, args: &[&str]| -> Result<Vec<String>> { Ok(git(cwd, args).must()?.lines().map(str::to_string).collect()) };
    let mut seen = lines(cwd, &["log", "--walk-reflogs", "--format=%H", "HEAD"])?;
    let own = lines(cwd, &["for-each-ref", "--format=%(objecttype) %(objectname) %(*objecttype) %(*objectname)", "refs/worktree/", "refs/bisect/"])?;
    // A tag also names the commit it points at.
    for line in &own {
        let words: Vec<&str> = line.split(' ').collect();
        seen.extend(words.chunks_exact(2).filter(|pair| pair[0] == "commit").map(|pair| pair[1].to_string()));
    }
    seen.sort_unstable();
    seen.dedup();
    if seen.is_empty() {
        return Ok(());
    }
    let mut ask = vec!["rev-list", "--ignore-missing"];
    ask.extend(seen.iter().map(String::as_str));
    ask.extend(["--not", "--branches", "--tags", "--remotes", "--glob=refs/disk-manager/*"]);
    let loose: HashSet<String> = lines(repo, &ask)?.into_iter().collect();
    seen.retain(|commit| loose.contains(commit));
    let tips = if seen.len() > 1 {
        let mut ask = vec!["merge-base", "--independent"];
        ask.extend(seen.iter().map(String::as_str));
        lines(repo, &ask)?
    } else {
        seen
    };
    for tip in tips {
        git(repo, &["update-ref", &format!("refs/disk-manager/{}", &tip[..12]), &tip]).must()?;
    }
    Ok(())
}

fn remove_worktree(item: &Item, path: &str, repo: &str, config: &Config, backup: Option<&str>) -> Result<()> {
    refuse_mounts(&real(path).ok_or("it is gone")?)?;
    if let Some(folder) = backup {
        back_up(item, path, folder)?;
        if let Some(late) = changed(item, recheck(config, item)?.0.as_ref()) {
            return Err(format!("not deleted, it changed during the backup: {late}"));
        }
    } else {
        for file in changes(path, &config.noise()?)?.noise {
            fs::remove_file(format!("{path}/{file}")).map_err(|e| format!("{file}: {e}"))?;
        }
    }
    keep_loose_commits(path, repo)?;
    refuse_mounts(&real(path).ok_or("it is gone")?)?;
    // Without --force git itself refuses when anything uncommitted is left, but the user's settings can hide new files from it.
    let mut args = vec!["-c", "status.showUntrackedFiles=all", "worktree", "remove"];
    args.extend(backup.map(|_| "--force"));
    args.push(path);
    git(repo, &args).minutes(30).must().map(drop)
}

fn perform(item: &Item, config: &Config, backup: Option<&str>) -> Result<()> {
    match &item.action {
        Action::RemovePath { path, root } => remove_folder(path, root),
        Action::Worktree { path, repo } => remove_worktree(item, path, repo, config, backup),
        Action::Simulator { udid } => cmd("/usr/bin/xcrun", &["simctl", "delete", udid]).minutes(10).must().map(drop),
        Action::Runtime { id } => cmd("/usr/bin/xcrun", &["simctl", "runtime", "delete", id]).minutes(10).must().map(drop),
        Action::Emulator { path, ini } => {
            // The entry in Android Studio may have been pointed at another emulator.
            let text = fs::read_to_string(ini).unwrap_or_default();
            let named = text.lines().find_map(|l| l.strip_prefix("path=")).and_then(|p| real(p.trim()));
            let own = named == real(path);
            remove_folder(path, parent(path))?;
            // Someone may have pointed it elsewhere meanwhile.
            if !own || fs::read_to_string(ini).unwrap_or_default() != text {
                return Ok(());
            }
            match fs::remove_file(ini) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(format!("{ini}: {e}")),
                _ => Ok(()),
            }
        }
    }
}

pub fn clean(config: &Config, plan: &Plan, ids: &[String], discard: bool, progress: &mut dyn FnMut(&str)) -> Result<Cleaned> {
    let find = |id: &String| plan.items.iter().find(|i| i.id == *id).ok_or_else(|| format!("{id} is not in plan {}", plan.id));
    let items = ids.iter().map(find).collect::<Result<Vec<_>>>()?;
    if plan.machine != machine()? {
        return Err(format!("plan {} was made on another Mac ({})", plan.id, plan.host));
    }
    if discard && items.len() != 1 {
        return Err("--discard takes one item at a time".into());
    }
    let before = disk_space()?.0;
    let mut outcomes = Vec::new();
    for item in items {
        let mut backup = None;
        let (status, Refusal { why: detail, reasons }) = match refuse(plan, item, discard) {
            Some(refusal) => ("skipped", refusal),
            None => {
                progress(&item.name);
                match one(config, plan, item, &mut backup) {
                    Ok(None) => ("deleted", item.recovery.clone().into()),
                    Ok(Some(refusal)) => ("skipped", refusal),
                    Err(error) => {
                        let entry = LogEntry { error: Some(error.clone()), ..entry("failed", plan, item, &backup) };
                        log(config, &entry)?;
                        ("failed", Text::from(error).into())
                    }
                }
            }
        };
        outcomes.push(Outcome { id: item.id.clone(), name: item.name.clone(), status, detail, reasons, backup });
    }
    Ok(Cleaned { outcomes, before, after: disk_space()?.0 })
}

fn entry(event: &str, plan: &Plan, item: &Item, backup: &Option<String>) -> LogEntry {
    LogEntry { at: iso(now()), event: event.into(), plan: plan.id.clone(), item: item.clone(), freed: None, backup: backup.clone(), error: None }
}

/// Deletes one item, or says why it was left alone.
fn one(config: &Config, plan: &Plan, item: &Item, backup: &mut Option<String>) -> Result<Option<Refusal>> {
    let (again, warnings) = recheck(config, item)?;
    if let Some(mut late) = changed(item, again.as_ref()) {
        late.reasons.extend(warnings.into_iter().map(Text::from));
        return Ok(Some(late));
    }
    let again = again.ok_or("it is gone")?;
    if needs_discard(&again) {
        *backup = Some(format!("{}/backups/{}-{}", config.state, plan.id, item.id));
    }
    let free = disk_space()?.0;
    // Nothing is deleted unless the log can be written.
    log(config, &entry("start", plan, item, backup))?;
    perform(&again, config, backup.as_deref())?;
    log(config, &LogEntry { freed: Some(disk_space()?.0 - free), ..entry("deleted", plan, item, backup) })?;
    Ok(None)
}
