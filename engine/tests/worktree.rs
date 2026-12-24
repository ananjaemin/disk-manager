mod common;
use common::{Temp, Worker, sh_in};
use disk_manager::clean::{Outcome, clean};
use disk_manager::collect::{Context, worktrees::find_repos, worktrees::worktrees};
use disk_manager::config::Config;
use disk_manager::history::History;
use disk_manager::scan::machine;
use disk_manager::sizes::Sizes;
use disk_manager::store::each_log;
use disk_manager::text::join;
use disk_manager::types::{HistoryEntry, Item, Plan, Verdict};
use disk_manager::usage::Usage;
use disk_manager::util::{exists, iso, now};
use std::fs;

fn git(cwd: &str, args: &[&str]) -> String {
    let own = ["-c", "user.name=t", "-c", "user.email=t@example.com", "-c", "commit.gpgsign=false"];
    sh_in(cwd, "git", &[&own, args].concat())
}

trait Say {
    fn why(&self) -> String;
}

impl Say for Item {
    fn why(&self) -> String {
        join(&self.reasons)
    }
}

trait Full {
    fn full(&self) -> String;
}

impl Full for Outcome {
    fn full(&self) -> String {
        format!("{} {}", self.detail, join(&self.reasons))
    }
}

struct Repo {
    t: Temp,
    main: String,
    config: Config,
}

impl Repo {
    fn new() -> Repo {
        let t = Temp::new();
        let (main, origin) = (t.dir("repos/app"), t.at("origin.git"));
        git(&t.0, &["init", "-q", "--bare", "-b", "main", &origin]);
        git(&main, &["init", "-q", "-b", "main"]);
        t.file("repos/app/.gitignore", "node_modules\n.env.local\nevidence\n*.secret\n");
        t.file("repos/app/a.txt", "a\n");
        git(&main, &["add", "."]);
        git(&main, &["commit", "-qm", "first"]);
        git(&main, &["remote", "add", "origin", &origin]);
        git(&main, &["push", "-q", "-u", "origin", "main"]);
        git(&main, &["remote", "set-head", "origin", "main"]);
        let mut config = Config { repo_roots: vec![t.at("repos")], state: t.at("state"), ..Config::default() };
        config.idle_days.worktree = 0;
        Repo { t, main, config }
    }

    fn add(&self, name: &str) -> String {
        let folder = self.t.at(&format!("trees/{name}"));
        git(&self.main, &["worktree", "add", "-q", "-b", name, &folder]);
        folder
    }

    fn look(&self, config: &Config, usage: Usage, history: History) -> Vec<Item> {
        let mut ctx = Context { config, usage, history, now: now(), sizes: Sizes::Skipped, warnings: vec![], only: None };
        let items = worktrees(&mut ctx).unwrap();
        assert_eq!(ctx.warnings, Vec::<String>::new());
        items
    }

    fn find(&self, folder: &str) -> Item {
        self.find_with(folder, Usage::default(), History::default())
    }

    fn find_with(&self, folder: &str, usage: Usage, history: History) -> Item {
        let items = self.look(&self.config, usage, history);
        items.into_iter().find(|i| i.path.as_deref() == Some(folder)).expect("the worktree is listed")
    }

    fn plan(&self, item: &Item) -> Plan {
        let machine = machine().unwrap();
        Plan { id: "p".into(), host: "h".into(), chip: "c".into(), machine, created_at: iso(now()), free: 0, total: 0, items: vec![item.clone()], warnings: vec![] }
    }

    fn remove(&self, item: &Item, discard: bool) -> Outcome {
        clean(&self.config, &self.plan(item), std::slice::from_ref(&item.id), discard, &mut |_| ()).unwrap().outcomes.remove(0)
    }
}

#[test]
fn a_merged_clean_worktree_is_ready_and_deleting_it_keeps_the_branch() {
    let r = Repo::new();
    let folder = r.add("done");
    r.t.file("trees/done/node_modules/x", "");
    r.t.file("trees/done/.watchman-cookie-1", "");
    let item = r.find(&folder);
    assert_eq!((item.verdict, item.reasons.len(), item.facts["toolLeftovers"].as_i64()), (Verdict::Ready, 0, Some(1)));
    let done = r.remove(&item, false);
    assert_eq!(done.status, "deleted", "{}", done.detail);
    assert!(!exists(&folder));
    assert!(git(&r.main, &["branch", "--list", "done"]).contains("done"));
    let mut events = Vec::new();
    each_log(&r.config, |e| events.push(e.event));
    assert_eq!(events, ["start", "deleted"]);
}

#[test]
fn unsaved_work_is_refused_then_backed_up_and_deleted_with_discard() {
    let r = Repo::new();
    let folder = r.add("dirty");
    r.t.file("trees/dirty/a.txt", "changed\n");
    r.t.file("trees/dirty/새 파일.txt", "new\n");
    r.t.file("trees/dirty/.env.local", "x=1\n");
    let item = r.find(&folder);
    assert_eq!(item.verdict, Verdict::Check);
    assert_eq!(item.loses, ["M a.txt", "?? 새 파일.txt", "ignored: .env.local"]);
    assert!(r.remove(&item, false).full().contains("saved nowhere else"));
    assert!(exists(&folder));

    let done = r.remove(&item, true);
    assert_eq!(done.status, "deleted", "{}", done.detail);
    let (backup, restored) = (done.backup.unwrap(), r.t.at("restored"));
    git(&r.main, &["worktree", "add", "-q", &restored, "dirty"]);
    git(&restored, &["apply", &format!("{backup}/changes.patch")]);
    sh_in(&restored, "tar", &["-xzf", &format!("{backup}/files.tar.gz")]);
    let read = |name: &str| fs::read_to_string(format!("{restored}/{name}")).unwrap();
    assert_eq!([read("a.txt"), read("새 파일.txt"), read(".env.local")], ["changed\n", "new\n", "x=1\n"]);
}

#[test]
fn work_that_appears_after_the_scan_stops_the_delete() {
    let r = Repo::new();
    let item = r.find(&r.add("late"));
    let late = r.t.file("trees/late/late.txt", "");
    assert_eq!(r.remove(&item, false).status, "skipped");
    assert!(exists(&late));
}

#[test]
fn a_file_written_after_the_second_look_stops_the_delete_whatever_the_git_settings() {
    use std::os::unix::fs::PermissionsExt;
    let r = Repo::new();
    let folder = r.add("racing");
    git(&r.main, &["config", "status.showUntrackedFiles", "no"]);
    // The commit left behind by the reset is kept in a ref, and git runs this hook when that ref is made.
    git(&folder, &["commit", "-q", "--allow-empty", "-m", "left behind"]);
    git(&folder, &["reset", "-q", "--hard", "HEAD~1"]);
    let late = format!("{folder}/late.txt");
    let hook = r.t.file("hooks/reference-transaction", &format!("#!/bin/sh\necho x > '{late}'\n"));
    fs::set_permissions(&hook, fs::Permissions::from_mode(0o755)).unwrap();
    git(&r.main, &["config", "core.hooksPath", &r.t.at("hooks")]);
    let done = r.remove(&r.find(&folder), false);
    assert!(exists(&late), "{}", done.full());
    assert_eq!(done.status, "failed", "{}", done.full());
}

/// One scan that remembers, and how many worktrees git had to read.
fn remembering(r: &Repo, config: &Config) -> (usize, Vec<Item>) {
    // macOS writes its change log a moment after the change.
    std::thread::sleep(std::time::Duration::from_millis(1500));
    let sizes = Sizes::remembered(r.t.at("sizes.json"), 1);
    let mut ctx = Context { config, usage: Usage::default(), history: History::default(), now: now(), sizes, warnings: vec![], only: None };
    let items = worktrees(&mut ctx).unwrap();
    let Sizes::Remembered { saved, .. } = &ctx.sizes else { unreachable!() };
    let read = saved.trees_read;
    ctx.sizes.save().unwrap();
    (read, items)
}

#[test]
fn what_git_said_is_reused_only_while_nothing_changed() {
    let r = Repo::new();
    let folder = r.add("quiet");
    let scan = || remembering(&r, &r.config);
    assert_eq!((scan().0, scan().0), (1, 0));
    // A file watcher's marker comes and goes.
    fs::remove_file(r.t.file("trees/quiet/.watchman-cookie-7", "")).unwrap();
    assert_eq!(scan().0, 0);
    r.t.file("trees/quiet/new.txt", "x");
    let (read, items) = scan();
    assert_eq!((read, &items[0].loses), (1, &vec!["?? new.txt".to_string()]));
    assert_eq!(scan().0, 0);
    // Staging changes only the index, which lives in the main repository.
    git(&folder, &["add", "new.txt"]);
    assert_eq!(scan().1[0].loses, ["A new.txt"]);
    // So do the ignore rules.
    r.t.file("trees/quiet/kept.tmp", "x");
    assert_eq!(scan().1[0].loses.len(), 2);
    let rules = r.t.file("repos/app/.git/info/exclude", "*.tmp\n");
    assert_eq!(scan().1[0].loses, ["A new.txt", "ignored: kept.tmp"]);
    // Even when a sync tool keeps the date.
    let before = fs::metadata(&rules).unwrap().modified().unwrap();
    fs::write(&rules, "*.tmq\n").unwrap();
    fs::File::options().write(true).open(&rules).unwrap().set_modified(before).unwrap();
    assert_eq!(scan().1[0].loses, ["A new.txt", "?? kept.tmp"]);
}

#[test]
fn a_changed_noise_setting_is_not_answered_from_memory() {
    let r = Repo::new();
    r.add("noisy");
    r.t.file("trees/noisy/a.leftover", "x");
    let mut loose = r.config.clone();
    loose.noise.push("\\.leftover$".into());
    assert_eq!(remembering(&r, &loose).1[0].verdict, Verdict::Ready);
    assert_eq!(remembering(&r, &r.config).1[0].loses, ["?? a.leftover"]);
}

#[test]
fn a_commit_merged_in_one_clone_is_not_merged_in_another() {
    let r = Repo::new();
    let first = r.add("work");
    git(&first, &["commit", "-q", "--allow-empty", "-m", "shared"]);
    // A second clone whose main already has the commit. Its name sorts first, so it is asked first.
    let (other, origin) = (r.t.at("repos/a-clone"), r.t.at("other.git"));
    git(&r.t.0, &["clone", "-q", "--bare", &r.main, &origin]);
    git(&origin, &["update-ref", "refs/heads/main", "work"]);
    git(&r.t.0, &["clone", "-q", "-b", "main", &origin, &other]);
    git(&other, &["worktree", "add", "-q", "-b", "same", &r.t.at("trees/same")]);
    for _ in 0..2 {
        let items = remembering(&r, &r.config).1;
        let verdict = |name: &str| items.iter().find(|i| i.path == Some(r.t.at(name))).unwrap().verdict;
        assert_eq!((verdict("trees/same"), verdict("trees/work")), (Verdict::Ready, Verdict::Check));
    }
    git(&first, &["push", "-q", "origin", "work"]);
    let items = remembering(&r, &r.config).1;
    let pushed = items.iter().find(|i| i.path.as_ref() == Some(&first)).unwrap();
    assert_eq!(pushed.facts["unpushed"].as_i64(), Some(0));
}

#[test]
fn a_folder_in_use_or_with_a_running_agent_is_blocked() {
    let r = Repo::new();
    let folder = r.add("busy");
    assert_eq!(r.find_with(&folder, Usage::only(&folder, "node"), History::default()).verdict, Verdict::Blocked);
    assert_eq!(r.find_with(&folder, Usage::default(), thread(&folder, true, true)).verdict, Verdict::Blocked);
}

fn thread(folder: &str, live: bool, open: bool) -> History {
    let entry = HistoryEntry { source: "T3 Code".into(), title: "t".into(), at: None, reference: "r".into(), live, open };
    History { threads: vec![(folder.to_string(), entry)], ..History::default() }
}

#[test]
fn a_thread_that_is_still_open_needs_a_look_until_it_is_settled() {
    let r = Repo::new();
    let folder = r.add("waiting");
    let open = r.find_with(&folder, Usage::default(), thread(&format!("{folder}/app"), false, true));
    assert_eq!((open.verdict, open.why().as_str()), (Verdict::Check, "a thread that works here is still open in T3 Code"));
    assert_eq!(r.find_with(&folder, Usage::default(), thread(&folder, false, false)).verdict, Verdict::Ready);
}

#[test]
fn a_git_folder_that_is_no_repository_does_not_hide_the_ones_below_it() {
    let r = Repo::new();
    let folder = r.add("hidden");
    r.t.file("repos/.git/tool/state.json", "{}");
    assert_eq!(find_repos(&r.config.repo_roots), std::slice::from_ref(&r.main));
    assert_eq!(r.find(&folder).verdict, Verdict::Ready);
    // A real repository is not searched any further, and a worktree's `.git` file is enough.
    git(&r.main, &["init", "-q", "vendor/inner"]);
    assert_eq!(find_repos(&[r.t.at("repos"), folder.clone()]), [r.main.clone(), folder]);
}

#[test]
fn a_real_process_working_in_the_folder_is_noticed_by_the_second_look() {
    let r = Repo::new();
    let folder = r.add("open");
    let item = r.find(&folder);
    let _worker = Worker::new(&folder);
    let outcome = r.remove(&item, false);
    assert_eq!(outcome.status, "skipped");
    assert!(outcome.full().contains("in use by sleep"), "{}", outcome.detail);
}

#[test]
fn commits_on_no_branch_are_blocked_and_unpushed_commits_need_a_look() {
    let r = Repo::new();
    let loose = r.t.at("trees/loose");
    git(&r.main, &["worktree", "add", "-q", "--detach", &loose]);
    assert_eq!(r.find(&loose).verdict, Verdict::Ready);
    git(&loose, &["commit", "-q", "--allow-empty", "-m", "only here"]);
    assert_eq!(r.find(&loose).verdict, Verdict::Blocked);

    let local = r.add("local");
    git(&local, &["commit", "-q", "--allow-empty", "-m", "not pushed"]);
    let item = r.find(&local);
    assert_eq!((item.verdict, item.facts["unpushed"].as_i64()), (Verdict::Check, Some(1)));
    assert!(item.why().contains("the branch stays"));
}

#[test]
fn commits_on_a_branch_that_claude_code_can_overwrite_are_told_apart() {
    let r = Repo::new();
    let folder = r.add("worktree-login");
    assert_eq!(r.find(&folder).verdict, Verdict::Ready);
    git(&folder, &["commit", "-q", "--allow-empty", "-m", "only here"]);
    let why = r.find(&folder).why();
    assert!(why.contains("can overwrite branch worktree-login") && !why.contains("the branch stays"), "{why}");
}

#[test]
fn recent_work_and_protected_folders() {
    let r = Repo::new();
    let folder = r.add("recent");
    let mut careful = r.config.clone();
    careful.idle_days.worktree = 3;
    let items = r.look(&careful, Usage::default(), History::default());
    assert!(items[0].why().contains("last activity today"));
    let kept = Config { protect: vec![r.t.at("trees")], ..r.config.clone() };
    assert!(r.look(&kept, Usage::default(), History::default()).iter().all(|i| i.path.as_ref() != Some(&folder)));
}

#[test]
fn every_ignored_file_is_backed_up_however_many_there_are() {
    let r = Repo::new();
    let folder = r.add("many");
    for i in 0..30 {
        r.t.file(&format!("trees/many/{i}.secret"), "x");
    }
    r.t.file("trees/many/evidence/deep/shot.png", "x");
    let done = r.remove(&r.find(&folder), true);
    assert_eq!(done.status, "deleted", "{}", done.detail);
    let names = sh_in("/", "tar", &["-tzf", &format!("{}/files.tar.gz", done.backup.unwrap())]);
    assert_eq!(names.lines().filter(|n| n.ends_with(".secret")).count(), 30);
    assert!(names.contains("evidence/deep/shot.png"));
}

#[test]
fn the_backup_keeps_staged_and_working_versions_whatever_the_diff_settings() {
    let r = Repo::new();
    let folder = r.add("staged");
    git(&r.main, &["config", "diff.external", "/usr/bin/true"]);
    let file = r.t.file("trees/staged/a.txt", "staged\n");
    git(&folder, &["add", "a.txt"]);
    fs::write(&file, "working\n").unwrap();
    let done = r.remove(&r.find(&folder), true);
    assert_eq!(done.status, "deleted", "{}", done.detail);
    let backup = done.backup.unwrap();
    let saved = |name: &str| fs::read_to_string(format!("{backup}/{name}")).unwrap();
    assert!(saved("staged.patch").contains("+staged"));
    assert!(saved("changes.patch").contains("+working"));
    assert_eq!(sh_in("/", "tar", &["-xzOf", &format!("{backup}/files.tar.gz"), "./a.txt"]), "working");
}

#[test]
fn an_edit_to_a_file_that_was_already_changed_stops_the_delete() {
    let r = Repo::new();
    let folder = r.add("again");
    let file = r.t.file("trees/again/a.txt", "one\n");
    let item = r.find(&folder);
    fs::write(file, "one and more\n").unwrap();
    let outcome = r.remove(&item, true);
    assert_eq!(outcome.status, "skipped");
    assert!(outcome.full().contains("changed after you saw it"), "{}", outcome.detail);
}

#[test]
fn edits_hidden_from_git_status_are_blocked() {
    let r = Repo::new();
    for flag in ["--skip-worktree", "--assume-unchanged"] {
        let folder = r.add(&format!("hidden{flag}"));
        git(&folder, &["update-index", flag, "a.txt"]);
        fs::write(format!("{folder}/a.txt"), "hidden edit\n").unwrap();
        assert_eq!(r.find(&folder).verdict, Verdict::Blocked, "{flag}");
    }
}

#[test]
fn worktrees_with_submodules_are_blocked() {
    let r = Repo::new();
    let folder = r.add("parent");
    git(&folder, &["-c", "protocol.file.allow=always", "submodule", "add", "-q", &r.t.at("origin.git"), "sub"]);
    git(&folder, &["commit", "-qm", "add submodule"]);
    assert!(r.find(&folder).why().contains("submodules"));
    // The folder can go while its commits stay behind in git's own folder.
    git(&folder, &["submodule", "deinit", "-q", "-f", "sub"]);
    git(&folder, &["reset", "-q", "--hard", "HEAD~1"]);
    let item = r.find(&folder);
    assert_eq!(item.verdict, Verdict::Blocked, "{:?}", item.reasons);
    assert!(exists(&folder) && r.remove(&item, true).status == "skipped");
}

#[test]
fn files_in_a_submodule_that_was_never_fetched_are_blocked() {
    let r = Repo::new();
    let head = git(&r.main, &["rev-parse", "HEAD"]);
    let folder = r.add("unfetched");
    git(&folder, &["update-index", "--add", "--cacheinfo", &format!("160000,{head},lib")]);
    git(&folder, &["commit", "-qm", "add a submodule"]);
    r.t.dir("trees/unfetched/lib");
    assert_eq!(r.find(&folder).verdict, Verdict::Check);
    r.t.file("trees/unfetched/lib/mywork.txt", "x");
    assert_eq!(r.find(&folder).verdict, Verdict::Blocked);
}

#[test]
fn an_unfinished_merge_and_a_lock_are_blocked() {
    let r = Repo::new();
    let folder = r.add("merging");
    let state = git(&folder, &["rev-parse", "--absolute-git-dir"]);
    fs::write(format!("{state}/MERGE_HEAD"), "x").unwrap();
    git(&r.main, &["worktree", "lock", &folder]);
    let reasons = r.find(&folder).why();
    assert!(reasons.contains("unfinished git operation: MERGE_HEAD") && reasons.contains("locked"), "{reasons}");
}

#[test]
fn commits_left_behind_by_a_reset_survive() {
    let r = Repo::new();
    let folder = r.add("amended");
    git(&folder, &["commit", "-q", "--allow-empty", "-m", "first version"]);
    let old = git(&folder, &["rev-parse", "HEAD"]);
    git(&folder, &["reset", "-q", "--hard", "HEAD~1"]);
    let done = r.remove(&r.find(&folder), false);
    assert_eq!(done.status, "deleted", "{}", done.detail);
    assert!(git(&r.main, &["for-each-ref", "--contains", &old]).contains("refs/disk-manager/"));
}

#[test]
fn unreadable_agent_history_blocks_because_an_agent_may_be_running() {
    let r = Repo::new();
    let folder = r.add("unknown");
    let history = History { failed: vec!["T3 Code".into()], ..History::default() };
    assert_eq!(r.find_with(&folder, Usage::default(), history).verdict, Verdict::Blocked);
}

#[test]
fn a_plan_from_another_mac_is_refused() {
    let r = Repo::new();
    let item = r.find(&r.add("elsewhere"));
    let plan = Plan { machine: "other".into(), ..r.plan(&item) };
    assert!(clean(&r.config, &plan, std::slice::from_ref(&item.id), false, &mut |_| ()).unwrap_err().contains("another Mac"));
}

#[test]
fn work_inside_an_ignored_build_folder_is_found_and_backed_up() {
    let r = Repo::new();
    r.t.file("repos/app/.git/info/exclude", "build\ndist\n");
    let folder = r.add("outputs");
    r.t.file("trees/outputs/build/app.js", "x");
    r.t.file("trees/outputs/node_modules/pkg/test/example.pem", "x");
    // CocoaPods ships this in some packages.
    r.t.file("trees/outputs/build/lib/.git", "gitdir: ../../.git/modules/lib\n");
    assert_eq!(r.find(&folder).verdict, Verdict::Ready);
    r.t.file("trees/outputs/build/keys/upload.p12", "only copy");
    git(&folder, &["clone", "-q", &r.t.at("origin.git"), "dist/SourcePackages/checkouts/lib"]);
    r.t.file("trees/outputs/dist/SourcePackages/checkouts/lib/draft.pem", "unsaved");
    let item = r.find(&folder);
    assert_eq!(item.loses, ["ignored: build/keys/upload.p12", "ignored: dist/SourcePackages/checkouts/lib/"]);
    assert_eq!(r.remove(&item, false).status, "skipped");
    let done = r.remove(&item, true);
    assert_eq!(done.status, "deleted", "{}", done.detail);
    let names = sh_in("/", "tar", &["-tzf", &format!("{}/files.tar.gz", done.backup.unwrap())]);
    assert!(names.contains("build/keys/upload.p12") && names.contains("checkouts/lib/draft.pem") && names.contains("checkouts/lib/.git/HEAD"), "{names}");
}

#[test]
fn a_new_staged_version_stops_the_delete_although_the_file_is_the_same() {
    let r = Repo::new();
    let folder = r.add("restaged");
    let file = r.t.file("trees/restaged/a.txt", "one\n");
    git(&folder, &["add", "a.txt"]);
    fs::write(&file, "working\n").unwrap();
    let item = r.find(&folder);
    let blob = r.t.file("blob", "two\n");
    let id = git(&folder, &["hash-object", "-w", &blob]);
    git(&folder, &["update-index", "--cacheinfo", &format!("100644,{id},a.txt")]);
    let outcome = r.remove(&item, true);
    assert!(outcome.status == "skipped" && outcome.full().contains("changed after you saw it"), "{}", outcome.detail);
}

#[test]
fn a_ref_that_goes_away_with_the_worktree_saves_nothing() {
    let r = Repo::new();
    let detached = r.t.at("trees/detached");
    r.t.file("repos/app/a.txt", "stash me");
    git(&r.main, &["stash", "-q"]);
    git(&r.main, &["worktree", "add", "-q", "--detach", &detached]);
    git(&detached, &["commit", "-q", "--allow-empty", "-m", "only here"]);
    git(&detached, &["update-ref", "refs/worktree/mine", "HEAD"]);
    r.t.file("trees/detached/a.txt", "stashed on top of it");
    git(&detached, &["stash", "-q"]);
    assert_eq!(r.find(&detached).verdict, Verdict::Blocked);
    // Known only through a tag of this worktree, not through its log.
    let tree = git(&detached, &["rev-parse", "HEAD^{tree}"]);
    let tagged = git(&detached, &["commit-tree", &tree, "-m", "tagged"]);
    git(&detached, &["tag", "-a", "-m", "t", "temporary", &tagged]);
    git(&detached, &["update-ref", "refs/worktree/tag", "temporary"]);
    git(&detached, &["tag", "-d", "temporary"]);
    let old = git(&detached, &["rev-parse", "HEAD"]);
    git(&detached, &["checkout", "-q", "main~0"]);
    let done = r.remove(&r.find(&detached), false);
    assert_eq!(done.status, "deleted", "{}", done.detail);
    for commit in [&old, &tagged] {
        assert!(git(&r.main, &["for-each-ref", "--contains", commit]).contains("refs/disk-manager/"));
    }
}

#[test]
fn a_worktree_with_another_one_inside_is_blocked() {
    let r = Repo::new();
    r.t.file("repos/app/.git/info/exclude", "dist\nnotes\n");
    let folder = r.add("outer");
    for inside in ["dist/deep/pages", "notes/pages", "plain"] {
        let path = format!("{folder}/{inside}");
        git(&r.main, &["worktree", "add", "-q", "--detach", &path]);
        let reasons = r.find(&folder).why();
        assert!(reasons.contains(&format!("another worktree is inside it: {inside}")), "{inside}: {reasons}");
        git(&r.main, &["worktree", "remove", "--force", &path]);
    }
    // One that hangs on another repository, inside a clone git lists as a single folder.
    let elsewhere = r.t.at("elsewhere");
    git(&r.t.0, &["clone", "-q", &r.t.at("origin.git"), &elsewhere]);
    git(&folder, &["clone", "-q", &r.t.at("origin.git"), "clone"]);
    git(&elsewhere, &["worktree", "add", "-q", "--detach", &format!("{folder}/clone/linked")]);
    assert!(r.find(&folder).why().contains("another worktree is inside it: clone/linked"));
    git(&elsewhere, &["worktree", "remove", "--force", &format!("{folder}/clone/linked")]);
    // A clone with a worktree or submodule of its own is backed up whole.
    git(&format!("{folder}/clone"), &["worktree", "add", "-q", "--detach", "own"]);
    assert_eq!(r.find(&folder).verdict, Verdict::Check);
}

#[test]
fn a_changed_permission_is_seen_by_the_next_scan() {
    let r = Repo::new();
    let folder = r.add("notes");
    let note = r.t.file("trees/notes/notes.md", "x");
    assert_eq!((remembering(&r, &r.config).0, remembering(&r, &r.config).0), (1, 0));
    sh_in(&folder, "chmod", &["600", &note]);
    let (read, items) = remembering(&r, &r.config);
    assert_eq!(read, 1);
    let done = r.remove(&items[0], true);
    assert_eq!(done.status, "deleted", "{}", done.detail);
}

#[test]
fn a_worktree_with_a_disk_mounted_in_it_is_not_offered() {
    let r = Repo::new();
    let folder = r.add("disk");
    let (place, image) = (r.t.dir("trees/disk/node_modules/volume"), r.t.at("small.dmg"));
    sh_in("/", "hdiutil", &["create", "-quiet", "-size", "8m", "-fs", "HFS+", "-volname", "disk-manager-test-2", &image]);
    sh_in("/", "hdiutil", &["attach", "-quiet", "-nobrowse", "-mountpoint", &place, &image]);
    let item = r.find(&folder);
    sh_in("/", "hdiutil", &["detach", "-quiet", "-force", &place]);
    assert!(item.why().contains("another disk"), "{:?}", item.reasons);
}

#[test]
fn an_edit_of_the_same_length_inside_an_ignored_folder_stops_the_delete() {
    let r = Repo::new();
    let folder = r.add("drafts");
    let draft = r.t.file("trees/drafts/evidence/deep/draft.txt", "first");
    r.t.file("trees/drafts/evidence/newer.txt", "x");
    let item = r.find(&folder);
    let before = fs::metadata(&draft).unwrap().modified().unwrap();
    fs::write(&draft, "other").unwrap();
    fs::File::options().write(true).open(&draft).unwrap().set_modified(before).unwrap();
    assert_eq!(r.remove(&item, true).status, "skipped");
}

#[test]
fn settings_of_one_worktree_are_never_answered_from_memory() {
    let r = Repo::new();
    let folder = r.add("own");
    let scan = || remembering(&r, &r.config);
    r.t.file("trees/own/a.local", "x");
    git(&r.main, &["config", "extensions.worktreeConfig", "true"]);
    git(&folder, &["config", "--worktree", "core.excludesFile", &r.t.file("ignore", "*.local\n")]);
    assert_eq!(scan().1[0].loses, ["ignored: a.local"]);
    git(&folder, &["config", "--worktree", "core.excludesFile", "/dev/null"]);
    assert_eq!(scan().1[0].loses, ["?? a.local"]);
}

#[test]
fn an_unrelated_setting_does_not_make_git_read_everything_again() {
    let r = Repo::new();
    r.add("calm");
    assert_eq!(remembering(&r, &r.config).0, 1);
    git(&r.main, &["config", "branch.other.remote", "origin"]);
    assert_eq!(remembering(&r, &r.config).0, 0);
    git(&r.main, &["config", "core.fileMode", "false"]);
    assert_eq!(remembering(&r, &r.config).0, 1);
}

#[test]
fn worktrees_next_to_a_bare_repository_are_listed() {
    let r = Repo::new();
    let project = r.t.dir("repos/project");
    git(&project, &["clone", "-q", "--bare", &r.t.at("origin.git"), ".bare"]);
    r.t.file("repos/project/.git", "gitdir: ./.bare\n");
    git(&project, &["worktree", "add", "-q", "-b", "topic", "topic"]);
    r.find(&r.t.at("repos/project/topic"));
}
