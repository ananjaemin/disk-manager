mod common;
use common::{Temp, Worker, sh};
use disk_manager::clean::{assert_removable, changed, refuse};
use disk_manager::collect::Judge;
use disk_manager::advise::{advise, try_out};
use disk_manager::ai::{Wish, connect, disconnect, models};
use disk_manager::config::{Ai, Config, load};
use disk_manager::containers::Containers;
use disk_manager::history::{claude_sessions, t3_threads};
use disk_manager::measure::measure;
use disk_manager::render::size_text;
use disk_manager::say;
use disk_manager::sizes::{Need, Sizes};
use disk_manager::store::{LogEntry, log};
use disk_manager::types::{Action, HistoryEntry, Item, Kind, Plan, Size, Verdict};
use disk_manager::usage::{References, Usage, mentions, references};
use disk_manager::util::{DAY, HOME, MIB, iso, now, parent};
use std::os::unix::fs::symlink;
use std::os::unix::net::UnixListener;
use std::process::Command;
use std::time::Duration;

fn item() -> Item {
    Item {
        id: "cache-1".into(), kind: Kind::Cache, group: "build".into(), name: "n".into(), path: None, size: Size::default(), what: say!(""), last_activity: None,
        verdict: Verdict::Ready, reasons: vec![], recovery: say!(""), loses: vec![], history: vec![], facts: Default::default(),
        fingerprint: "f".into(), action: Action::RemovePath { path: "/a/b".into(), root: "/a".into() },
    }
}

fn plan(created_at: String) -> Plan {
    Plan { id: "p".into(), host: "h".into(), chip: "c".into(), machine: "m".into(), created_at, free: 0, total: 0, items: vec![], warnings: vec![] }
}

#[test]
fn only_a_real_folder_inside_its_known_parent_can_be_removed() {
    let t = Temp::new();
    let (folder, cache) = (t.dir("cache/one"), t.at("cache"));
    symlink(&folder, t.at("cache/link")).unwrap();
    t.file("cache/file", "");
    assert_eq!(assert_removable(&folder, &cache), Ok(()));
    for (target, root) in [
        (cache.as_str(), cache.as_str()),
        (&t.0, &cache),
        (&t.at("cache/link"), &cache),
        (&t.at("cache/file"), &cache),
        (&t.at("cache/one/../.."), &t.0),
        (&t.at("cache/./one"), &cache),
        (&t.at("cache/one/"), &cache),
        (&t.at("cache/one/."), &cache),
        (&t.at("cache/missing"), &cache),
        ("relative", &t.0),
        (&HOME, parent(&HOME)),
        (&format!("{}/Library", *HOME), &HOME),
        ("/usr/local", "/usr"),
        ("/", "/"),
        ("", ""),
    ] {
        assert!(assert_removable(target, root).is_err(), "{target}");
    }
}

#[test]
fn a_folder_with_another_disk_in_it_is_never_removed() {
    let t = Temp::new();
    let (folder, disk, image) = (t.dir("cache/one/disk"), t.at("cache/one"), t.at("small.dmg"));
    assert_eq!(assert_removable(&disk, &t.at("cache")), Ok(()));
    sh("hdiutil", &["create", "-quiet", "-size", "8m", "-fs", "HFS+", "-volname", "disk-manager-test", &image]);
    sh("hdiutil", &["attach", "-quiet", "-nobrowse", "-mountpoint", &folder, &image]);
    std::fs::write(format!("{folder}/precious"), "x").unwrap();
    let (inside, itself, size) = (assert_removable(&disk, &t.at("cache")), assert_removable(&folder, &disk), measure(&disk, 1));
    sh("hdiutil", &["detach", "-quiet", "-force", &folder]);
    assert!(inside.unwrap_err().contains("another disk") && itself.unwrap_err().contains("another disk"));
    assert_eq!(size.max, 0);
}

#[test]
fn a_plan_refuses_blocked_items_old_scans_and_unsaved_work() {
    let fresh = plan(iso(now()));
    assert_eq!(refuse(&fresh, &item(), false), None);
    for at in [iso(now() - DAY - 1000), iso(now() + DAY), "nonsense".into()] {
        assert!(refuse(&plan(at), &item(), false).unwrap().to_string().contains("more than a day old"));
    }
    assert!(refuse(&fresh, &Item { verdict: Verdict::Blocked, ..item() }, true).unwrap().to_string().contains("blocked"));
    let dirty = Item { kind: Kind::Worktree, verdict: Verdict::Check, loses: vec!["M a".into()], ..item() };
    assert!(refuse(&fresh, &dirty, false).unwrap().to_string().contains("--discard"));
    assert_eq!(refuse(&fresh, &dirty, true), None);
}

#[test]
fn the_second_look_refuses_anything_that_is_not_what_was_confirmed() {
    assert_eq!(changed(&item(), Some(&item())), None);
    assert!(changed(&item(), None).is_some());
    assert!(changed(&item(), Some(&Item { verdict: Verdict::Blocked, ..item() })).is_some());
    assert!(changed(&item(), Some(&Item { fingerprint: "other".into(), ..item() })).is_some());
    let elsewhere = Action::RemovePath { path: "/a/c".into(), root: "/a".into() };
    assert!(changed(&item(), Some(&Item { action: elsewhere, ..item() })).is_some());
    let seen = |reason: &str| Item { verdict: Verdict::Check, reasons: vec![reason.to_string().into()], ..item() };
    assert_eq!(changed(&seen("last used 9 day(s) ago"), Some(&seen("last used 10 day(s) ago"))), None);
    assert!(changed(&seen("last used 9 day(s) ago"), Some(&seen("named in ~/bot.json"))).unwrap().to_string().contains("new since the scan"));
}

#[test]
fn a_path_matches_itself_but_not_a_longer_sibling() {
    assert!(mentions("run --dir=/w/app --x", "/w/app"));
    assert!(mentions("/w/app/node_modules/.bin/vite", "/w/app"));
    assert!(mentions("/w/app-two /w/app", "/w/app"));
    assert!(!mentions("/w/app-two/x", "/w/app"));
}

fn random(file: &str, mib: usize) {
    sh("dd", &["if=/dev/urandom", &format!("of={file}"), "bs=1m", &format!("count={mib}")]);
}

#[test]
fn size_separates_blocks_shared_with_a_clone() {
    let t = Temp::new();
    let folder = t.dir("size");
    random(&t.at("big"), 8);
    sh("cp", &["-c", &t.at("big"), &t.at("size/clone")]);
    random(&t.at("size/own"), 2);
    sh("sync", &[]);
    for threads in [1, 4] {
        let size = measure(&folder, threads);
        assert_eq!((size.min, size.max, size.unreadable), (Some(2 * MIB), 10 * MIB, 0));
        assert_eq!(size_text(Size { min: size.min, max: size.max }), "2M to 10M");
    }
}

#[test]
fn hard_links_count_once_and_free_nothing_while_a_name_is_left() {
    let t = Temp::new();
    let folder = t.dir("links");
    random(&t.at("links/a"), 2);
    std::fs::hard_link(t.at("links/a"), t.at("links/b")).unwrap();
    sh("sync", &[]);
    assert_eq!((measure(&folder, 1).min, measure(&folder, 1).max), (Some(2 * MIB), 2 * MIB));
    std::fs::hard_link(t.at("links/a"), t.at("outside")).unwrap();
    assert_eq!((measure(&folder, 1).min, measure(&folder, 1).max), (Some(0), 2 * MIB));
}

#[test]
fn every_entry_is_found_whatever_the_number_of_threads() {
    let t = Temp::new();
    for i in 0..400 {
        t.file(&format!("tree/{}/{}/{i} 한글 이름이 조금 긴 파일.txt", i % 7, i % 31), "some text");
    }
    let expected = sh("du", &["-sk", &t.at("tree")]).split('\t').next().unwrap().parse::<i64>().unwrap() * 1024;
    for threads in [1, 2, 8] {
        assert_eq!(measure(&t.at("tree"), threads).max, expected);
    }
}

#[test]
fn a_folder_that_cannot_be_read_is_reported() {
    let t = Temp::new();
    let closed = t.dir("tree/closed");
    sh("chmod", &["000", &closed]);
    let found = measure(&t.at("tree"), 2).unreadable;
    sh("chmod", &["700", &closed]);
    assert_eq!(found, 1);
    assert_eq!(measure(&t.at("missing"), 1).unreadable, 1);
}

#[test]
fn a_remembered_size_is_used_until_something_inside_changes() {
    let t = Temp::new();
    let (quiet, busy) = (t.dir("quiet"), t.dir("busy/deep"));
    let busy_top = t.at("busy");
    t.file("quiet/a", "x");
    let scan = || {
        // macOS writes its change log a moment after the change.
        std::thread::sleep(Duration::from_millis(1500));
        let mut sizes = Sizes::remembered(t.at("sizes.json"), 1);
        let found = [&quiet, &busy_top].map(|f| sizes.of(f, Need::Exact).max);
        let Sizes::Remembered { saved, .. } = &sizes else { unreachable!() };
        let counts = (saved.reused, saved.measured);
        sizes.save().unwrap();
        (found, counts)
    };
    assert_eq!(scan().1, (0, 2));
    assert_eq!(scan().1, (2, 0));
    random(&format!("{busy}/new"), 1);
    let (found, counts) = scan();
    assert_eq!(counts, (1, 1));
    assert_eq!(found[1], MIB);
    // Editing a file directly in the folder counts, although only the folder is reported.
    t.file("quiet/a", "z");
    assert_eq!(scan().1, (1, 1));
    // An item that is not offered as safe keeps the size of its last look, and says so.
    t.file("quiet/b", "y");
    std::thread::sleep(Duration::from_millis(1500));
    let mut sizes = Sizes::remembered(t.at("sizes.json"), 1);
    assert!(sizes.changed_after(&quiet).is_some() && sizes.changed_after(&busy_top).is_none());
    assert!(sizes.of(&quiet, Need::Recent).as_of.is_some());
    assert!(sizes.of(&quiet, Need::Exact).as_of.is_none());
    sizes.save().unwrap();
    // Another folder moved to the same place is a different folder.
    t.dir("other");
    std::fs::rename(&quiet, t.at("old")).unwrap();
    std::fs::rename(t.at("other"), &quiet).unwrap();
    assert_eq!(scan().1, (1, 1));
}

#[test]
fn open_files_are_found_through_a_symlinked_parent() {
    let t = Temp::new();
    let folder = t.dir("새 폴더");
    let quiet = t.dir("quiet");
    symlink(&t.0, t.at("alias")).unwrap();
    let _worker = Worker::new(&folder);
    let usage = Usage::read(&Config::default()).unwrap();
    assert!(usage.of(&t.at("alias/새 폴더")).active.join(",").contains("sleep"));
    assert!(usage.of(&quiet).active.is_empty());
}

#[test]
#[ignore = "a program for the next test to run"]
fn nap() {
    std::thread::sleep(Duration::from_secs(60));
}

#[test]
fn open_and_mapped_files_block_even_from_another_working_folder() {
    let t = Temp::new();
    let program = t.dir("bin");
    std::fs::copy(std::env::current_exe().unwrap(), t.at("bin/napper")).unwrap();
    t.file("held/file", "x");
    let mut mapped = Command::new(t.at("bin/napper")).args(["--ignored", "--exact", "nap"]).current_dir("/").spawn().unwrap();
    let held = std::fs::File::open(t.at("held/file")).unwrap();
    let mut open = Command::new("sleep").arg("60").current_dir("/").stdin(held).spawn().unwrap();
    std::thread::sleep(Duration::from_secs(1));
    let usage = Usage::read(&Config::default()).unwrap();
    let found = (usage.of(&program).active, usage.of(&t.at("held")).active);
    for child in [&mut mapped, &mut open] {
        child.kill().unwrap();
        child.wait().unwrap();
    }
    assert!(found.0.join(",").contains("napper"), "{found:?}");
    assert!(found.1.join(",").contains("sleep"), "{found:?}");
}

#[test]
#[ignore = "a program for the next test to run"]
fn delegate() {
    disk_manager::process::stop_together();
    disk_manager::process::cmd("sh", &["-c", "trap '' TERM; exec >&- 2>&-; sleep 61.5; :"]).output();
}

#[test]
fn stopping_this_program_stops_the_one_it_runs() {
    let running = || Command::new("pgrep").args(["-f", "^sleep 61.5"]).output().unwrap().status.success();
    let mut child = Command::new(std::env::current_exe().unwrap()).args(["--ignored", "--exact", "delegate"]).spawn().unwrap();
    let until = |wanted: bool| (0..100).any(|_| running() == wanted || { std::thread::sleep(Duration::from_millis(100)); false });
    assert!(until(true));
    unsafe { libc::kill(child.id() as i32, libc::SIGTERM) };
    assert!(!child.wait().unwrap().success());
    assert!(until(false));
}

#[test]
fn an_interrupted_delete_shows_in_the_log() {
    let t = Temp::new();
    let config = Config { state: t.at("state"), ..Config::default() };
    for (event, id) in [("start", "cache-done"), ("deleted", "cache-done"), ("start", "cache-cut")] {
        let entry = LogEntry { at: iso(now()), event: event.into(), plan: "p".into(), item: Item { id: id.into(), ..item() }, freed: None, backup: None, error: None };
        log(&config, &entry).unwrap();
    }
    let found: Vec<LogEntry> = serde_json::from_slice(&cli(&t, &["log", "--json"]).stdout).unwrap();
    assert_eq!(found.iter().map(|e| (e.event.as_str(), e.item.id.as_str())).collect::<Vec<_>>(), [("deleted", "cache-done"), ("unfinished", "cache-cut")]);
}

#[test]
fn watchers_do_not_block() {
    let used = Usage::only("/w/app/x", "watchman").of("/w/app");
    assert!(used.active.is_empty() && used.passive == ["watchman (1)"]);
    assert!(Usage::only("/w/app-two", "node").of("/w/app").active.is_empty());
}

/// Answers like Docker until the test ends.
fn docker(socket: &str, answer: &'static str) {
    use std::io::{Read, Write};
    let listener = UnixListener::bind(socket).unwrap();
    std::thread::spawn(move || {
        for mut caller in listener.incoming().flatten() {
            let _ = caller.read(&mut [0; 1024]);
            let _ = caller.write_all(answer.as_bytes());
        }
    });
}

#[test]
fn a_folder_that_a_running_container_mounts_is_in_use() {
    let t = Temp::new();
    // A tool that is not running leaves its socket behind.
    drop(UnixListener::bind(t.at("old")).unwrap());
    let context = |name: &str, host: &str| t.file(&format!("contexts/{name}/meta.json"), &format!(r#"{{"Endpoints":{{"docker":{{"Host":"{host}"}}}}}}"#));
    context("far", "ssh://user@example.com");
    context("off", &format!("unix://{}", t.at("off")));
    let ask = || Containers::ask(&t.at("old"), &t.at("contexts"));
    assert!(ask().failed.is_empty() && ask().mounts.is_empty());

    context("on", &format!("unix://{}", t.at("on")));
    let list = r#"[{"Names":["/web"],"Mounts":[{"Type":"bind","Source":"/w/app/src"},{"Type":"volume","Source":""}]},
        {"Names":["/db"],"Mounts":[{"Type":"bind","Source":"/host_mnt/w/data"}]},{"Names":["/none"],"Mounts":[]}]"#;
    docker(&t.at("on"), format!("HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n{list}").leak());
    let mut usage = Usage::default();
    usage.containers = ask();
    assert_eq!((usage.of("/w/app").active, usage.of("/w/data").active), (vec!["web (container)".to_string()], vec!["db (container)".to_string()]));
    let other = usage.of("/w/app-two");
    assert!(other.active.is_empty() && other.unknown.is_empty());
}

#[test]
fn docker_that_runs_but_does_not_answer_is_not_a_docker_without_containers() {
    let t = Temp::new();
    for (name, answer) in [("error", "HTTP/1.1 500 Internal Server Error\r\nConnection: close\r\n\r\n[]"), ("cut", "HTTP/1.1 200 OK\r\nContent-Length: 99\r\n\r\n[]"), ("odd", "HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n[{}]")] {
        docker(&t.at(name), answer);
        let mut usage = Usage::default();
        usage.containers = Containers::ask(&t.at(name), &t.at("none"));
        assert_eq!(usage.of("/w/app").unknown, [t.at(name)]);
        let mut judge = Judge::default();
        judge.used(&usage.of("/w/app"));
        assert_eq!(judge.finish().0, Verdict::Check);
    }
    t.file("contexts/broken/meta.json", "{");
    assert_eq!(Containers::ask(&t.at("none"), &t.at("contexts")).failed, [t.at("contexts/broken/meta.json")]);
}

#[test]
fn claude_code_sessions_are_matched_to_the_exact_folder() {
    let t = Temp::new();
    t.file("-w-my-app/1.jsonl", "");
    assert_eq!(claude_sessions("/w/my.app", &t.0).unwrap().title, "1 session");
    assert!(claude_sessions("/w/my", &t.0).is_none());
}

#[test]
fn a_misspelled_setting_is_an_error() {
    let t = Temp::new();
    let file = t.file("config.json", r#"{"protects": []}"#);
    assert!(load(&file).unwrap_err().contains("unknown field `protects`"));
}

#[test]
fn protection_covers_the_folder_what_is_inside_it_and_what_contains_it() {
    let t = Temp::new();
    let kept = t.dir("kept/work");
    symlink(&kept, t.at("shortcut")).unwrap();
    for written in [format!("{kept}/"), t.at("shortcut")] {
        let file = t.file("protect.json", &serde_json::json!({ "protect": [written] }).to_string());
        let config = load(&file).unwrap();
        assert!(config.protects(&kept) && config.protects(&format!("{kept}/deep")) && config.protects(parent(&kept)), "{written}");
        assert!(!config.protects(&format!("{kept}-other")));
    }
    let typo = load(&t.file("typo.json", r#"{"protect": ["/no/such/folder/"]}"#)).unwrap();
    assert!(typo.protects("/no/such/folder/x"));
}

#[test]
fn a_reference_search_reads_large_files_and_says_when_it_misses_a_folder() {
    let t = Temp::new();
    let script = t.file("scripts/run.sh", &format!("{}emulator -avd test-phone\n", "x".repeat(64 * 1024 - 18)));
    t.file("scripts/node_modules/x.sh", "test-phone");
    t.file("scripts/notes.md", "test-phone");
    let search = |roots: Vec<String>, name: &str| {
        let config = Config { reference_roots: roots, ..Config::default() };
        references(&config, &[vec!["zz-nothing".into()], vec![name.to_string()]]).pop().unwrap()
    };
    assert_eq!(search(vec![t.at("scripts")], "test-phone"), References { files: vec![script], complete: true });
    assert_eq!(search(vec![t.at("scripts")], "no-such-phone"), References { files: vec![], complete: true });
    assert!(!search(vec![t.at("scripts"), t.at("missing")], "no-such-phone").complete);
}

#[test]
fn a_damaged_t3_code_database_is_an_error_not_an_empty_history() {
    let t = Temp::new();
    let file = t.file("broken.sqlite", &"not a database, but long enough to be read as one".repeat(40));
    assert!(t3_threads(&file).is_err());
    assert!(t3_threads(&t.at("absent.sqlite")).unwrap().is_empty());
}

#[test]
fn a_t3_code_thread_is_running_until_its_run_has_ended() {
    let t = Temp::new();
    let file = t.at("t3.sqlite");
    let mut sql = "create table orchestration_v2_projection_threads (thread_id, title, updated_at, payload_json, archived_at, deleted_at);
        create table orchestration_v2_projection_runs (thread_id, status);
        insert into orchestration_v2_projection_threads values
          ('settled', 't', '', '{\"worktreePath\":\"/w\",\"settledAt\":\"x\"}', null, null), ('archived', 't', '', '{\"worktreePath\":\"/w\"}', 'x', null),
          ('deleted', 't', '', '{\"worktreePath\":\"/w\"}', null, 'x'), ('elsewhere', 't', '', '{}', null, null);"
        .to_string();
    let running = ["preparing", "queued", "starting", "running", "waiting", "a later state"];
    let ended = ["completed", "interrupted", "failed", "cancelled", "rolled_back"];
    for state in running.iter().chain(&ended) {
        sql += &format!("insert into orchestration_v2_projection_threads values ('{state}', 't', '', '{{\"worktreePath\":\"/w\"}}', null, null);");
        sql += &format!("insert into orchestration_v2_projection_runs values ('{state}', 'completed'), ('{state}', '{state}');");
    }
    sh("/usr/bin/sqlite3", &[&file, &sql]);
    let found = t3_threads(&file).unwrap();
    let names = |pick: fn(&HistoryEntry) -> bool| found.iter().filter(|(_, h)| pick(h)).map(|(_, h)| h.reference.as_str()).collect::<Vec<_>>();
    assert_eq!(names(|h| h.live), running);
    assert_eq!(names(|h| h.open), [&running[..], &ended].concat());
    assert_eq!(names(|h| !h.open), ["settled", "archived"]);
}

fn cli(t: &Temp, args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_disk-manager")).args(args).env("DISK_MANAGER_STATE", t.at("state")).output().unwrap()
}

/// An AI on this Mac that gives one answer to everybody, and hands over what it was sent.
fn fake_ai(answer: &str) -> (String, std::sync::mpsc::Receiver<String>) {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/v1/messages", listener.local_addr().unwrap());
    let (send, heard) = std::sync::mpsc::channel();
    let body = serde_json::json!({ "content": [{ "type": "text", "text": answer }] }).to_string();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let (mut got, mut piece) = (Vec::new(), [0u8; 4096]);
            loop {
                let n = stream.read(&mut piece).unwrap();
                got.extend_from_slice(&piece[..n]);
                let text = String::from_utf8_lossy(&got).into_owned();
                let Some((head, rest)) = text.split_once("\r\n\r\n") else { continue };
                let length = head.lines().find_map(|l| l.to_lowercase().strip_prefix("content-length: ").map(|n| n.parse::<usize>().unwrap())).unwrap_or(0);
                if rest.len() >= length {
                    let _ = send.send(text);
                    break;
                }
            }
            write!(stream, "HTTP/1.1 200 OK\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}", body.len()).unwrap();
        }
    });
    (url, heard)
}

#[test]
fn an_opinion_is_asked_for_once_and_file_contents_stay_here() {
    let t = Temp::new();
    let (url, heard) = fake_ai(r#"{"opinions": [{"id": "cache-1", "what": "old builds", "advice": "delete", "why": "comes back"}]}"#);
    let secret = t.file("secrets/key", "s3cret\n");
    let holder = t.file("cache/.env", "PASSWORD=hunter2");
    let config = Config { state: t.at("state"), ai: Some(Ai { url, model: "m".into(), key_file: Some(secret), keychain: false }), ..Config::default() };
    let own = Item { path: Some(parent(&holder).to_string()), size: Size { min: Some(1), max: 9 * MIB }, name: "say \"hi\" \\ now".into(), ..item() };
    let plan = Plan { items: vec![own, Item { id: "cache-2".into(), verdict: Verdict::Blocked, ..item() }], ..plan(iso(now())) };
    let first = advise(&config, &plan, "Korean", &mut |_| ()).unwrap();
    assert_eq!((first.asked, first.problem, first.opinions["cache-1"].what.as_str()), (1, None, "old builds"));
    let sent = heard.recv().unwrap();
    assert!(sent.contains("Bearer s3cret") && sent.contains("Korean") && !sent.contains("hunter2") && !sent.contains("cache-2"));
    let again = advise(&config, &plan, "Korean", &mut |_| ()).unwrap();
    assert_eq!((again.asked, again.opinions.len()), (0, 1));
    assert!(heard.try_recv().is_err());
    // An AI that is away is a problem to show, not a failed scan.
    let gone = Config { ai: Some(Ai { url: "http://127.0.0.1:9/v1/messages".into(), model: "m".into(), key_file: None, keychain: false }), ..config };
    assert!(advise(&gone, &plan, "English", &mut |_| ()).unwrap().problem.unwrap().to_string().contains("127.0.0.1:9 cannot be reached"));
}

/// Without a key of its own, so the keychain is not touched.
#[test]
fn an_ai_is_saved_only_when_it_works_and_the_other_settings_stay_as_written() {
    let t = Temp::new();
    let secret = t.file("key", "s3cret");
    let (url, heard) = fake_ai(r#"{"opinions": [{"id": "worktree-1", "what": "labels", "advice": "delete", "why": "merged"}]}"#);
    let server = url.rsplit_once("/v1").unwrap().0;
    let written = format!("{{\n  \"repoRoots\": [ \"~/b\",\"~/a\" ],\n  \"ai\": {{\"url\": \"{server}/v1/messages\", \"model\": \"old\", \"keyFile\": \"{secret}\"}},\n  \"idleDays\": {{ \"worktree\": 0 }}\n}}\n");
    let real = t.file("dotfiles/config.json", &written);
    let file = t.at("config.json");
    symlink(&real, &file).unwrap();
    let now = load(&file).unwrap().ai;
    let wish = |model: &str| Wish { url: url.clone(), model: model.into(), key: String::new() };

    let refused = connect(&file, now.as_ref(), &wish("new"), |_, _| Err(say!("no"))).unwrap_err();
    assert_eq!((refused.to_string().as_str(), std::fs::read_to_string(&real).unwrap()), ("no", written.clone()));
    assert!(connect(&file, now.as_ref(), &wish(""), try_out).is_err() && heard.try_recv().is_err());

    connect(&file, now.as_ref(), &wish("new"), try_out).unwrap();
    let sent = heard.recv().unwrap();
    assert!(sent.contains("Bearer s3cret") && sent.contains("shop/feat/labels"));
    let saved = std::fs::read_to_string(&real).unwrap();
    let ai = load(&file).unwrap().ai.unwrap();
    assert_eq!((ai.url, ai.model.as_str(), ai.key_file, ai.keychain), (url.clone(), "new", Some(secret), false));
    assert!(saved.starts_with("{\n  \"repoRoots\": [ \"~/b\",\"~/a\" ],\n  \"ai\": {\n    \"url\"") && saved.ends_with("  \"idleDays\": { \"worktree\": 0 }\n}\n"), "{saved}");
    assert!(std::fs::symlink_metadata(&file).unwrap().is_symlink());

    // It answers, but not like this program needs it, and not with a list of models.
    assert_eq!(models(now.as_ref(), &wish("")).unwrap(), Vec::<String>::new());

    disconnect(&file, now.as_ref()).unwrap();
    assert!(load(&file).unwrap().ai.is_none());
    assert_eq!(load(&file).unwrap().idle_days.worktree, 0);
    disconnect(&t.at("none/config.json"), None).unwrap();
    assert!(load(&t.at("none/config.json")).is_ok());
}

#[test]
fn an_empty_host_name_never_falls_back_to_this_mac_and_clean_needs_a_named_plan() {
    let t = Temp::new();
    let error = |args: &[&str]| String::from_utf8(cli(&t, args).stderr).unwrap();
    assert!(error(&["status", "--host", ""]).contains("no host"));
    assert!(error(&["status", "--host="]).contains("no host"));
    assert!(error(&["clean", "latest", "cache-1", "--confirmed"]).contains("name the plan"));
    assert!(error(&["scan", "--confirm"]).contains("unknown option"));
}

/// The promise to the user: looking at a disk must not cost memory. Fails when a change breaks it.
#[test]
fn a_walk_over_many_files_stays_small() {
    let t = Temp::new();
    for dir in 0..60 {
        let folder = t.dir(&format!("many/{dir}"));
        for file in 0..200 {
            std::fs::write(format!("{folder}/{file}"), "").unwrap();
        }
    }
    let peak = || {
        let mut usage: libc::rusage = unsafe { std::mem::zeroed() };
        unsafe { libc::getrusage(libc::RUSAGE_SELF, &mut usage) };
        usage.ru_maxrss
    };
    let before = peak();
    assert_eq!(measure(&t.at("many"), 4).unreadable, 0);
    assert!(peak() - before < 4 * MIB, "grew by {} KB", (peak() - before) / 1024);
}
