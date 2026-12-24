use super::{Context, Judge, first, item_id};
use crate::facts;
use crate::process::{Run, cmd};
use crate::say;
use crate::sizes::{Tree, top};
use crate::types::{Action, Activity, HistoryEntry, Item, Kind, Size};
use crate::util::{
    DAY, Result, base, children, exists, hash, home, idle_days, is_dir, is_inside, iso, millis, now, parent, parse_iso, read_json, real, same, tilde, write_private,
};
use regex_lite::Regex;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::os::unix::fs::MetadataExt;

/// Folders that a build or install brings back when the whole folder is ignored.
const REBUILDABLE: [&str; 29] = [
    "node_modules", "dist", "build", "out", "target", "coverage", "Pods", "DerivedData", "generated", "__generated__", "__pycache__", "venv",
    ".next", ".nuxt", ".turbo", ".expo", ".cache", ".parcel-cache", ".venv", ".gradle", ".cxx", ".kotlin", ".svelte-kit", ".pytest_cache",
    ".mypy_cache", ".ruff_cache", ".eslintcache", "expo-env.d.ts", "next-env.d.ts",
];
const REBUILDABLE_FILES: usize = 26;

/// True for an ignored file that nothing would bring back. Git lists a folder with a trailing slash only
/// when all of it is ignored, so a signing key ignored inside a tracked `build` folder is still reported.
pub fn is_keepsake(listed: &str, noise: &[Regex]) -> bool {
    let name = base(listed);
    if noise.iter().any(|n| n.is_match(name)) {
        return false;
    }
    match listed.strip_suffix('/') {
        Some(folder) => !(REBUILDABLE[..REBUILDABLE_FILES].contains(&name) || folder == ".husky/_" || folder.ends_with("/.husky/_")),
        None => !(REBUILDABLE[REBUILDABLE_FILES..].contains(&name) || [".tsbuildinfo", ".log", ".example"].iter().any(|end| name.ends_with(end))),
    }
}

/// Downloaded packages can contain the pointer of a submodule, to a repository that was never here.
fn is_packaged(folder: &str) -> bool {
    let pointer = std::fs::read_to_string(format!("{folder}/.git")).unwrap_or_default();
    pointer.contains(".git/modules/") && git_dir(folder).is_none()
}

/// What an ignored folder holds that nothing brings back. Reads names only, so it costs little.
/// Paths are relative to `root`.
#[derive(Default)]
struct Search {
    root: String,
    /// The folder that is searched, as a full real path.
    top: String,
    /// Look for signing keys too.
    keys: bool,
    /// Keys, checkouts, and folders that cannot be read.
    found: Vec<String>,
    /// Worktrees of any repository. Their commits are elsewhere, so a backup of the folder misses them.
    worktrees: Vec<String>,
}

impl Search {
    const KEYS: [&str; 7] = ["p12", "pfx", "p8", "jks", "keystore", "pem", "key"];

    fn run(root: &str, folder: &str, keys: bool, depth: u32) -> Search {
        let top = format!("{root}/{folder}");
        let mut search = Search { root: root.to_string(), top: real(&top).unwrap_or(top), keys, ..Search::default() };
        search.visit(folder, depth);
        search
    }

    /// A checkout whose repository is outside the folder. A package that brought its own submodules is not.
    fn is_linked(&self, checkout: &str) -> bool {
        !is_dir(&format!("{checkout}/.git")) && git_dir(checkout).and_then(|d| real(&d)).is_none_or(|d| !is_inside(&d, &self.top))
    }

    fn visit(&mut self, folder: &str, left: u32) {
        let entries = match std::fs::read_dir(format!("{}/{folder}", self.root)) {
            Ok(entries) => entries,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return,
            // What cannot be looked at may hold anything.
            Err(_) => return self.found.push(format!("{folder}/")),
        };
        let entries: Vec<_> = entries.flatten().filter_map(|e| Some((e.file_name().into_string().ok()?, e.file_type().ok()?))).collect();
        // A checkout is backed up as a whole, but a worktree further down still matters.
        let whole = entries.iter().any(|(name, _)| name == ".git") && !is_packaged(&format!("{}/{folder}", self.root));
        if whole {
            self.found.push(format!("{folder}/"));
            if self.is_linked(&format!("{}/{folder}", self.root)) {
                self.worktrees.push(folder.to_string());
            }
        }
        for (name, kind) in entries {
            let path = format!("{folder}/{name}");
            if kind.is_dir() && left > 0 && name != ".git" {
                let before = self.found.len();
                self.visit(&path, left - 1);
                if whole {
                    self.found.truncate(before);
                }
            } else if self.keys && !whole && name.rsplit_once('.').is_some_and(|(_, end)| Self::KEYS.contains(&end)) {
                self.found.push(path);
            }
        }
    }
}

pub fn find_repos(roots: &[String]) -> Vec<String> {
    fn visit(dir: &str, left: u32, found: &mut Vec<String>) {
        let dot = format!("{dir}/.git");
        // Tools leave a `.git` folder that is no repository. The ones below it still count.
        if exists(&dot) && (!is_dir(&dot) || exists(&format!("{dot}/HEAD"))) {
            found.push(dir.to_string());
        } else if left > 0 {
            for child in children(dir) {
                if base(&child) != "node_modules" && is_dir(&child) {
                    visit(&child, left - 1, found);
                }
            }
        }
    }
    let mut found = Vec::new();
    roots.iter().for_each(|root| visit(root, 3, &mut found));
    found
}

/// The `.git` folder a checkout shares with its worktrees. Reads what `git rev-parse --git-common-dir` reads.
fn common_dir(checkout: &str) -> Option<String> {
    let dot = format!("{checkout}/.git");
    if is_dir(&dot) {
        return real(&dot);
    }
    let own = git_dir(checkout)?;
    match std::fs::read_to_string(format!("{own}/commondir")) {
        Ok(common) => real(&join(&own, common.trim())),
        // `.git` points at the repository itself, such as a `.bare` folder next to it.
        Err(_) => real(&own),
    }
}

/// The folder where git keeps the state of one worktree.
fn git_dir(checkout: &str) -> Option<String> {
    let text = std::fs::read_to_string(format!("{checkout}/.git")).ok()?;
    let path = join(checkout, text.trim().strip_prefix("gitdir: ")?);
    is_dir(&path).then_some(path)
}

fn join(folder: &str, path: &str) -> String {
    if path.starts_with('/') { path.to_string() } else { format!("{folder}/{path}") }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Listed {
    pub path: String,
    pub head: String,
    pub branch: Option<String>,
    pub locked: bool,
}

pub fn parse_list(output: &str) -> Vec<Listed> {
    // The first entry is the main checkout, which is never offered.
    let blocks = output.split("\n\n").skip(1);
    blocks
        .filter_map(|block| {
            let value = |key: &str| block.lines().find_map(|l| l.strip_prefix(key));
            if value("prunable").is_some() {
                return None;
            }
            Some(Listed {
                path: value("worktree ")?.to_string(),
                head: value("HEAD ")?.to_string(),
                branch: value("branch refs/heads/").map(str::to_string),
                locked: value("locked").is_some(),
            })
        })
        .collect()
}

/// Files in `git status -z`: somebody's work, and leftovers from tools.
#[derive(Default, Debug, PartialEq)]
pub struct Changes {
    pub work: Vec<String>,
    pub noise: Vec<String>,
    skip: bool,
}

impl Changes {
    pub fn add(&mut self, entry: &str, noise: &[Regex]) {
        if std::mem::take(&mut self.skip) || entry.len() < 4 {
            return;
        }
        let (state, file) = (&entry[..2], &entry[3..]);
        // A rename or copy is followed by its old name.
        self.skip = state.contains(['R', 'C']);
        if state == "??" && noise.iter().any(|n| n.is_match(base(file))) {
            self.noise.push(file.to_string());
        } else {
            self.work.push(format!("{} {file}", state.trim()));
        }
    }
}

/// Where a commit is safe. Others, such as a stash or the state of a bisect, come and go.
pub const LASTING: [&str; 4] = ["refs/heads/", "refs/tags/", "refs/remotes/", "refs/disk-manager/"];

pub fn changes(cwd: &str, noise: &[Regex]) -> Result<Changes> {
    let mut found = Changes::default();
    let status = git(cwd, &["status", "--porcelain=v1", "-z", "--untracked-files=all"]).minutes(5);
    status.must_split(0, |entry| found.add(entry, noise))?;
    Ok(found)
}

/// The file name in an entry of `Changes::work`.
pub fn changed_file(change: &str) -> &str {
    change.split_once(' ').map_or(change, |(_, file)| file)
}

/// Runs git without the user's file watcher: asking it makes it load the whole repository and write a
/// marker file, which would look like a change next time. Git then checks every file itself.
pub fn git<'a>(cwd: &'a str, args: &[&'a str]) -> Run<'a> {
    cmd("git", &["-c", "core.fsmonitor=false"]).args(args).cwd(cwd)
}

/// Everything git has to read the whole worktree for.
fn read_tree(cwd: &str, noise: &[Regex]) -> Result<Tree> {
    let status = changes(cwd, noise)?;
    let mut tree = Tree { work: status.work, noise: status.noise, ..Tree::default() };
    git(cwd, &["ls-files", "-z", "--others", "--ignored", "--exclude-standard", "--directory"]).minutes(5).must_split(0, |file| {
        let keepsake = !file.is_empty() && is_keepsake(file, noise);
        if keepsake {
            tree.ignored.push(file.to_string());
        }
        if let Some(folder) = file.strip_suffix('/') {
            // Packages are full of example keys, and too many to look through. Only a linked checkout matters there.
            let packages = base(folder) == "node_modules";
            let search = Search::run(cwd, folder, !packages, if packages { 2 } else { u32::MAX });
            tree.nested.extend(search.worktrees);
            if !keepsake {
                tree.ignored.extend(search.found);
            }
        }
    })?;
    // Git lists an untracked checkout as one folder.
    let untracked = tree.work.iter().map(|c| changed_file(c)).filter_map(|f| f.strip_suffix('/'));
    let inside: Vec<String> = untracked.flat_map(|f| Search::run(cwd, f, false, u32::MAX).worktrees).collect();
    tree.nested.extend(inside);
    // Git hides edits to files flagged skip-worktree (S) or assume-unchanged (lowercase).
    // Mode 160000 is a submodule. Git says nothing about files in one that was never fetched.
    git(cwd, &["ls-files", "-v", "-s", "-z"]).must_split(0, |line| {
        let Some((about, file)) = line.split_once('\t') else { return };
        let flag = about.as_bytes()[0];
        if (flag == b'S' || flag.is_ascii_lowercase()) && exists(&format!("{cwd}/{file}")) {
            tree.hidden += 1;
        }
        if about.contains(" 160000 ") && !children(&format!("{cwd}/{file}")).is_empty() {
            tree.submodules += 1;
        }
    })?;
    // The staged version of a file can change while the file itself does not.
    let staged = if tree.work.is_empty() { String::new() } else { git(cwd, &["diff-index", "--cached", "HEAD"]).must()? };
    let files = tree.work.iter().map(|c| changed_file(c)).chain(tree.ignored.iter().map(String::as_str));
    tree.marks = hash(&(staged, stamps(cwd, files)));
    Ok(tree)
}

/// One number for a file, or for everything in a folder, that changes with any edit. The change time is
/// set by macOS itself, so an edit that keeps the size and restores the date is seen too.
fn stamp(path: &str) -> u64 {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut sum = DefaultHasher::new();
    path.hash(&mut sum);
    let Ok(about) = std::fs::symlink_metadata(path) else { return sum.finish() };
    (about.mode(), about.ino(), about.len(), about.mtime(), about.mtime_nsec()).hash(&mut sum);
    // A folder's own times also move when a file watcher drops a marker, and its entries are looked at anyway.
    if !about.is_dir() {
        (about.ctime(), about.ctime_nsec()).hash(&mut sum);
        return sum.finish();
    }
    let entries = std::fs::read_dir(path).map(|all| all.flatten().filter_map(|e| e.path().into_os_string().into_string().ok()));
    entries.into_iter().flatten().fold(sum.finish(), |all, entry| all.wrapping_add(stamp(&entry)))
}

/// Notices an edit after the scan even when the list of files is the same.
fn stamps<'a>(cwd: &str, files: impl Iterator<Item = &'a str>) -> Vec<(&'a str, String)> {
    files.map(|file| (file, format!("{:x}", stamp(&format!("{cwd}/{}", file.trim_end_matches('/')))))).collect()
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PullRequest {
    number: u64,
    state: String,
    url: String,
    title: String,
    head_ref_oid: String,
    merged_at: Option<String>,
}

/// Where a commit stands in the repository's history.
#[derive(Clone, Serialize, Deserialize)]
struct Standing {
    /// Seconds since 1970.
    committed: i64,
    in_main: bool,
    /// Commits that are on no remote branch.
    unpushed: u64,
    /// Titles of the last commits: what the work was about.
    #[serde(default)]
    subjects: Vec<String>,
}

impl Standing {
    fn read(cwd: &str, head: &str) -> Result<Standing> {
        let in_main = git(cwd, &["merge-base", "--is-ancestor", head, "refs/remotes/origin/HEAD"]).output().0.code == Some(0);
        let count = |args: &[&str]| -> Result<i64> { git(cwd, args).must()?.parse().map_err(|_| format!("git {} gave no number", args[0])) };
        let unpushed = if in_main { 0 } else { count(&["rev-list", "--count", head, "--not", "--remotes"])? as u64 };
        let log = git(cwd, &["log", "-5", "--format=%ct %s", head]).must()?;
        let lines: Vec<(&str, &str)> = log.lines().filter_map(|l| l.split_once(' ')).collect();
        let committed = lines.first().and_then(|(at, _)| at.parse().ok()).ok_or("git gave no commit time")?;
        Ok(Standing { committed, in_main, unpushed, subjects: lines.iter().map(|(_, s)| s.to_string()).collect() })
    }
}

#[derive(Serialize, Deserialize)]
struct Answer<T> {
    at: i64,
    value: T,
}

/// Slow answers about commits. One that says the work is finished stays true, so it is kept. Any other
/// is asked again after a while: until then the item only looks less finished than it is.
#[derive(Default, Serialize, Deserialize)]
struct Answers {
    prs: BTreeMap<String, Answer<Option<PullRequest>>>,
    /// Commits that are in the main branch, by repository.
    in_main: BTreeMap<String, Answer<Standing>>,
    #[serde(skip)]
    file: String,
    #[serde(skip)]
    changed: bool,
}

impl Answers {
    /// `fresh` forgets everything: the second look before a delete asks again.
    fn open(state: &str, fresh: bool) -> Answers {
        let file = format!("{state}/answers.json");
        let mut all: Answers = if exists(&file) && !fresh { read_json(&file).unwrap_or_default() } else { Answers::default() };
        let recent = |at: i64, limit: i64| (0..limit).contains(&(now() - at));
        let merged = |key: &str, pr: &Option<PullRequest>| pr.as_ref().is_some_and(|pr| pr.state == "MERGED" && key.ends_with(&pr.head_ref_oid));
        all.prs.retain(|key, a| recent(a.at, if merged(key, &a.value) { 90 * DAY } else { DAY / 48 }));
        // Somebody can rewrite the main branch, so this is not kept for long either.
        all.in_main.retain(|_, a| recent(a.at, 7 * DAY));
        Answers { file: if fresh { String::new() } else { file }, ..all }
    }

    fn save(&self) -> Result<()> {
        if !self.changed || self.file.is_empty() {
            return Ok(());
        }
        write_private(&self.file, &serde_json::to_vec(self).map_err(|e| e.to_string())?)
    }

    fn standing(&mut self, repo: &str, cwd: &str, head: &str) -> Result<Standing> {
        let key = format!("{repo} {head}");
        if let Some(known) = self.in_main.get(&key) {
            return Ok(known.value.clone());
        }
        let value = Standing::read(cwd, head)?;
        if value.in_main {
            self.in_main.insert(key, Answer { at: now(), value: value.clone() });
            self.changed = true;
        }
        Ok(value)
    }

    fn pull_request(&mut self, repo: &str, cwd: &str, branch: &str, head: &str) -> Result<Option<PullRequest>> {
        let key = format!("{repo} {branch} {head}");
        if let Some(known) = self.prs.get(&key) {
            return Ok(known.value.clone());
        }
        let hosted = git(cwd, &["remote", "get-url", "origin"]).output().1.contains("github.com");
        let value = if hosted {
            let fields = "number,state,url,title,headRefOid,mergedAt";
            let ask = cmd("gh", &["pr", "list", "--state", "all", "--head", branch, "--limit", "5", "--json", fields]).cwd(cwd);
            let found: Vec<PullRequest> = serde_json::from_str(&ask.must()?).map_err(|e| e.to_string())?;
            found.iter().find(|pr| pr.state == "OPEN").or(found.first()).cloned()
        } else {
            None
        };
        self.prs.insert(key, Answer { at: now(), value: value.clone() });
        self.changed = true;
        Ok(value)
    }
}

/// The settings and ignore files that decide what git reports. None when unknown.
fn rules(ctx: &Context, checkout: &str, common: &str) -> Option<String> {
    let mut chosen = None;
    let mut settings = Vec::new();
    let ended = git(checkout, &["config", "-z", "--type=path", "--get-regexp", "^(core|status|extensions|filter|submodule)[.]"]).split(0, |line| {
        if let Some(file) = line.strip_prefix("core.excludesfile\n") {
            chosen = Some(file.to_string());
        }
        settings.push(line.to_string());
    });
    if ended.code != Some(0) {
        return None;
    }
    let settings_home = std::env::var("XDG_CONFIG_HOME").ok().filter(|p| !p.is_empty()).unwrap_or_else(|| home(".config"));
    let default = format!("{settings_home}/git/ignore");
    let shared = [format!("{common}/info/exclude"), format!("{common}/info/attributes"), chosen.unwrap_or(default)];
    let texts = shared.map(|f| std::fs::read(f).ok());
    Some(hash(&(&ctx.config.noise, settings, texts)))
}

fn describe(ctx: &mut Context, answers: &mut Answers, noise: &[Regex], repo: &str, shared: Option<&str>, listed: Listed) -> Result<Item> {
    let Listed { path: cwd, head, branch, locked } = listed;
    let cwd = cwd.as_str();
    let git_dir = git_dir(cwd).ok_or("its git folder is missing")?;
    let unfinished: Vec<String> = ["MERGE_HEAD", "CHERRY_PICK_HEAD", "REVERT_HEAD", "rebase-merge", "rebase-apply", "BISECT_LOG"]
        .iter()
        .filter(|name| exists(&format!("{git_dir}/{name}")))
        .map(|name| name.to_string())
        .collect();
    let history = ctx.history.of(cwd);
    let using = ctx.usage.of(cwd);
    let mut judge = Judge::default();
    judge.used(&using);
    judge.mounts(cwd);
    judge.block(history.iter().any(|h| h.live), || say!("an agent is running in it now"));
    let failed = &ctx.history.failed;
    judge.block(!failed.is_empty(), || say!("could not read {} history, so an agent may be running in it", failed.join(", ")));
    // Commits of a submodule stay here after its folder is gone.
    let kept = !children(&format!("{git_dir}/modules")).is_empty();
    judge.block(kept, || say!("it had submodules, whose commits may exist nowhere else"));
    judge.block(locked, || say!("locked with `git worktree lock`"));
    judge.block(!unfinished.is_empty(), || say!("unfinished git operation: {}", unfinished.join(", ")));

    // Someone is working here, so it is not offered and git need not read it.
    let tree = if judge.blocked() {
        Tree::default()
    } else {
        // The index and the ignore rules live outside the folder.
        let index = std::fs::metadata(format!("{git_dir}/index")).and_then(|m| Ok((m.len(), millis(m.modified()?)))).ok();
        // A worktree can have settings of its own.
        let own = exists(&format!("{git_dir}/config.worktree"));
        let rules = shared.filter(|_| !own);
        let key = format!("{head} {index:?} {}", rules.unwrap_or("unknown"));
        match rules.and_then(|_| ctx.sizes.tree(cwd, &key)) {
            Some(known) => known,
            None => {
                let before = top(cwd);
                let tree = read_tree(cwd, noise)?;
                ctx.sizes.remember_tree(cwd, key, before, &tree);
                tree
            }
        }
    };
    let Tree { work, ignored, .. } = &tree;
    judge.block(tree.submodules > 0, || say!("it has submodules, which can hold their own unsaved work"));
    judge.block(!tree.nested.is_empty(), || say!("another worktree is inside it: {}", first(&tree.nested, 3)));
    judge.block(tree.hidden > 0, || say!("git is told to ignore edits to {} file(s): see `git ls-files -v`", tree.hidden));
    // A branch checked out here holds its own commits.
    let saved = branch.is_some() || !git(repo, &[&["for-each-ref", "--count=1", "--contains", &head, "--format=%(refname)"], &LASTING[..]].concat()).must()?.is_empty();
    judge.block(!saved, || say!("its commits are on no branch or tag"));

    let Standing { committed, in_main, unpushed, subjects } = answers.standing(repo, cwd, &head)?;
    // Nothing a pull request says can unblock an item, so the network is left alone.
    let pr = match &branch {
        Some(branch) if !in_main && !judge.blocked() => answers.pull_request(repo, cwd, branch, &head).unwrap_or_else(|e| {
            ctx.warnings.push(format!("pull requests could not be checked for {}: {e}", tilde(cwd)));
            None
        }),
        _ => None,
    };
    let merged = in_main || pr.as_ref().is_some_and(|pr| pr.state == "MERGED" && pr.head_ref_oid == head);

    let mut last = Activity { at: iso(committed * 1000), source: "commit".into() };
    let used_git = std::fs::metadata(format!("{git_dir}/logs/HEAD")).and_then(|m| m.modified()).map(millis).ok();
    let seen = used_git.map(|t| (iso(t), "git".to_string())).into_iter();
    for (at, source) in seen.chain(history.iter().filter_map(|h| Some((h.at.clone()?, h.source.clone())))) {
        if parse_iso(&at) > parse_iso(&last.at) {
            last = Activity { at, source };
        }
    }
    let idle = idle_days(Some(&last.at), ctx.now).unwrap_or(0);

    let open: BTreeSet<&str> = history.iter().filter(|h| h.open && !h.live).map(|h| h.source.as_str()).collect();
    judge.doubt(!open.is_empty(), || say!("a thread that works here is still open in {}", open.into_iter().collect::<Vec<_>>().join(", ")));
    judge.doubt(!work.is_empty(), || say!("{} uncommitted file(s)", work.len()));
    judge.doubt(!ignored.is_empty(), || {
        match ignored.len() {
            ..5 => say!("ignored files git cannot restore: {}", first(ignored, 4)),
            all => say!("ignored files git cannot restore: {} and {} more", first(ignored, 4), all - 4),
        }
    });
    // GitHub keeps the commits of a merged pull request even after its branch is deleted.
    judge.doubt(unpushed > 0 && !merged, || match &branch {
        // Claude Code resets this branch without a look when it makes a worktree of the same name.
        Some(name) if name.starts_with("worktree-") => say!("{} commit(s) exist only on this Mac, and Claude Code can overwrite branch {}", unpushed, name),
        _ => say!("{} commit(s) exist only on this Mac (the branch stays)", unpushed),
    });
    judge.doubt(!merged, || match &pr {
        Some(pr) if pr.state == "MERGED" => say!("pull request #{} is merged, with newer commits here", pr.number),
        Some(pr) if pr.state == "OPEN" => say!("pull request #{} is open", pr.number),
        Some(pr) => say!("pull request #{} was closed without merging", pr.number),
        None => say!("no merged pull request found"),
    });
    judge.doubt(idle < ctx.config.idle_days.worktree, || {
        match idle {
            0 => say!("last activity today ({})", last.source),
            days => say!("last activity {} day(s) ago ({})", days, last.source),
        }
    });

    let size = ctx.sizes.of(cwd, judge.need());
    let (verdict, reasons) = judge.finish();
    let from_github = pr.as_ref().map(|pr| HistoryEntry {
        source: "GitHub".into(),
        title: format!("#{} {}: {}", pr.number, pr.state, pr.title),
        at: pr.merged_at.clone(),
        reference: pr.url.clone(),
        live: false,
        open: false,
    });
    Ok(Item {
        id: item_id(Kind::Worktree, cwd),
        kind: Kind::Worktree,
        group: "worktree".into(),
        name: format!("{}/{}", base(repo), branch.as_deref().unwrap_or(base(cwd))),
        path: Some(cwd.to_string()),
        size: Size { min: size.min, max: size.max },
        what: match pr {
            Some(pr) => say!("Git worktree of {}: {}", base(repo), pr.title),
            None => say!("Git worktree of {}", base(repo)),
        },
        last_activity: Some(last),
        verdict,
        reasons,
        recovery: match &branch {
            Some(_) => say!("The branch stays. Run `git worktree add` and install dependencies again."),
            None => say!("Check out commit {} again and install dependencies.", &head[..10.min(head.len())]),
        },
        history: from_github.into_iter().chain(history).collect(),
        facts: facts! {
            "head": head, "branch": branch, "uncommitted": work.len(), "toolLeftovers": tree.noise.len(),
            "unpushed": unpushed, "merged": merged, "commits": subjects, "sizeAsOf": size.as_of.map(iso), "watchedBy": (!using.passive.is_empty()).then(|| using.passive.join(", ")),
        },
        fingerprint: hash(&(&head, &branch, unpushed, &tree.marks, work)),
        loses: work.iter().cloned().chain(ignored.iter().map(|f| format!("ignored: {f}"))).collect(),
        action: Action::Worktree { path: cwd.to_string(), repo: repo.to_string() },
    })
}

pub fn worktrees(ctx: &mut Context) -> Result<Vec<Item>> {
    let noise = ctx.config.noise()?;
    let shared: BTreeSet<String> = find_repos(&ctx.config.repo_roots).iter().filter_map(|repo| common_dir(repo)).collect();
    let mut answers = Answers::open(&ctx.config.state, ctx.only.is_some());
    let mut items = Vec::new();
    for common in shared {
        // Without this folder the repository has no worktrees, and git need not be asked.
        if !is_dir(&format!("{common}/worktrees")) {
            continue;
        }
        let repo = if base(&common) == ".git" { parent(&common).to_string() } else { common.clone() };
        let (ended, list) = git(&repo, &["worktree", "list", "--porcelain"]).output();
        if ended.code != Some(0) {
            ctx.warn(format!("worktrees could not be listed for {}", tilde(&repo)));
            continue;
        }
        let shared = if ctx.only.is_none() { rules(ctx, &repo, &common) } else { None };
        for listed in parse_list(&list) {
            let path = same(listed.path.clone());
            let id = item_id(Kind::Worktree, &listed.path);
            if !is_dir(&listed.path) || !ctx.wants(&id) || ctx.config.protects(&listed.path) || ctx.config.protects(&path) {
                continue;
            }
            match describe(ctx, &mut answers, &noise, &repo, shared.as_deref(), listed) {
                Ok(item) => items.push(item),
                Err(e) => ctx.warn(format!("{} was skipped: {e}", tilde(&path))),
            }
        }
    }
    if let Err(e) = answers.save() {
        ctx.warn(e);
    }
    Ok(items)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;

    #[test]
    fn tool_leftovers_are_told_apart_from_work_and_renames_count_once() {
        let noise = Config::default().noise().unwrap();
        let mut found = Changes::default();
        for entry in ["?? .watchman-cookie-9", "?? src/.DS_Store", "?? notes.md", "R  new.ts", "old.ts", " M a.ts", ""] {
            found.add(entry, &noise);
        }
        assert_eq!(found.work, ["?? notes.md", "R new.ts", "M a.ts"]);
        assert_eq!(found.noise, [".watchman-cookie-9", "src/.DS_Store"]);
    }

    #[test]
    fn the_main_checkout_and_missing_worktrees_are_never_listed() {
        let listing = "worktree /r\nHEAD 1\nbranch refs/heads/main\n\nworktree /w\nHEAD 2\nbranch refs/heads/feat/x\nlocked\n\nworktree /gone\nHEAD 3\ndetached\nprunable x\n\n";
        assert_eq!(parse_list(listing), [Listed { path: "/w".into(), head: "2".into(), branch: Some("feat/x".into()), locked: true }]);
    }

    #[test]
    fn only_whole_build_folders_count_as_rebuildable() {
        let noise = Config::default().noise().unwrap();
        let listed = [
            "node_modules/", "app/dist/", ".husky/_/", "x.tsbuildinfo", ".watchman-cookie-1", "next-env.d.ts", "logs/a.log",
            "android/app/upload.keystore", "build/signing.p12", "evidence/", ".env", "build", "my-build/",
        ];
        let kept: Vec<_> = listed.into_iter().filter(|f| is_keepsake(f, &noise)).collect();
        assert_eq!(kept, ["android/app/upload.keystore", "build/signing.p12", "evidence/", ".env", "build", "my-build/"]);
    }
}
