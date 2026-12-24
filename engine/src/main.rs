use disk_manager::advise::{advise, try_out};
use disk_manager::ai::{self, Answer, Wish};
use disk_manager::clean::{clean, needs_discard, refuse};
use disk_manager::config::{self, Config};
use disk_manager::process::{be_polite, stop_together};
use disk_manager::render::{self, size_text, total};
use disk_manager::scan::scan;
use disk_manager::sizes::Sizes;
use disk_manager::store::{LogEntry, Sample, each_log, each_sample, load_plan, pretty, save_plan, save_sample, save_summary};
use disk_manager::types::{Item, Kind};
use disk_manager::util::{DAY, Result, disk_space, gib, iso, now, parse_iso, read_json, tilde};
use disk_manager::timer;
use serde::Serialize;
use serde_json::json;
use std::collections::VecDeque;
use std::io::{IsTerminal, Read, Write};
use std::os::unix::process::CommandExt;

const HELP: &str = "disk-manager: find what fills a developer Mac and delete it only after you confirm.

  scan [--kind cache,model,worktree,simulator,runtime,emulator]
                          measure and explain; deletes nothing
      --fresh             read every folder again instead of only those that changed
      --background        slower, on the efficiency cores: for scans nobody waits for
      --quiet             only save the plan and its summary
  show <id>               everything known about one item of the latest scan
  advise [plan file]      ask the AI from the config what the items of a scan were for
      --language <name>   the language of its answer
  ai models|connect       list the models of an AI, or try it out and save it;
                          reads its url, model and key as JSON
  ai disconnect           forget it and its key
  clean <plan> <id>...    check the items again, then delete them
      --confirmed         a person has approved exactly these items (needed without a terminal)
      --discard           one item: back up its unsaved work, then delete it
  log [text]              what was deleted, when, and how to get it back
  status                  free space now and over time
  sample                  record free space once
  timer on|off            record free space every hour with a launch agent

  --host <name>           run on another Mac from the config
  --json                  machine-readable output
";

#[derive(Default)]
struct Args {
    words: Vec<String>,
    kind: Option<String>,
    host: Option<String>,
    language: Option<String>,
    /// Everything except --host, to run on another Mac.
    rest: Vec<String>,
    json: bool,
    confirmed: bool,
    discard: bool,
    fresh: bool,
    background: bool,
    quiet: bool,
    help: bool,
}

fn parse(given: impl Iterator<Item = String>) -> Result<Args> {
    let mut args = Args::default();
    let mut given = given;
    let mut only_words = false;
    while let Some(arg) = given.next() {
        if only_words || !arg.starts_with('-') || arg == "-" {
            args.rest.push(arg.clone());
            args.words.push(arg);
            continue;
        }
        let (name, value) = match arg.split_once('=') {
            Some((name, value)) => (name.to_string(), Some(value.to_string())),
            None => (arg.clone(), None),
        };
        if ["--host", "--kind", "--language"].contains(&name.as_str()) {
            let value = value.or_else(|| given.next()).ok_or_else(|| format!("{name} needs a value"))?;
            if name == "--host" {
                args.host = Some(value);
            } else if name == "--language" {
                args.rest.push(format!("--language={value}"));
                args.language = Some(value);
            } else {
                args.rest.push(format!("--kind={value}"));
                args.kind = Some(value);
            }
            continue;
        }
        args.rest.push(arg.clone());
        let flag = match arg.as_str() {
            "--json" => &mut args.json,
            "--confirmed" => &mut args.confirmed,
            "--discard" => &mut args.discard,
            "--fresh" => &mut args.fresh,
            "--background" => &mut args.background,
            "--quiet" => &mut args.quiet,
            "--help" | "-h" => &mut args.help,
            "--" => &mut only_words,
            _ => return Err(format!("unknown option {arg}")),
        };
        *flag = true;
    }
    Ok(args)
}

fn quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

/// Becomes `ssh`, so nothing of this program stays in memory while the other Mac works.
fn remote(config: &Config, name: &str, args: &[String]) -> Result<i32> {
    let host = config.hosts.get(name).ok_or_else(|| format!("no host \"{name}\" in {}", tilde(&config::config_file())))?;
    let words: Vec<String> = args.iter().map(|a| quote(a)).collect();
    let command = format!("zsh -lc {}", quote(&format!("{} {}", host.command, words.join(" "))));
    let options = ["-o", "BatchMode=yes", "-o", "ConnectTimeout=10", "-o", "ServerAliveInterval=30", "--"];
    Err(format!("ssh: {}", std::process::Command::new("ssh").args(options).args([&host.ssh, &command]).exec()))
}

fn print(json: bool, data: &impl Serialize, text: impl FnOnce() -> String) -> Result<()> {
    let mut out = if json { pretty(data)? } else { text().into_bytes() };
    out.push(b'\n');
    // A closed pipe, such as `| head`, is not an error.
    let _ = std::io::stdout().write_all(&out);
    Ok(())
}

fn kinds(given: Option<&str>) -> Result<Vec<Kind>> {
    let Some(given) = given else { return Ok(Kind::ALL.to_vec()) };
    given.split(',').map(|name| Kind::ALL.into_iter().find(|k| k.name() == name).ok_or_else(|| format!("unknown kind {name}"))).collect()
}

fn run() -> Result<i32> {
    let args = parse(std::env::args().skip(1))?;
    let Some((command, rest)) = args.words.split_first().filter(|_| !args.help) else {
        print!("{HELP}\nConfig: {}\n", tilde(&config::config_file()));
        return Ok(0);
    };
    let config = config::load(&config::config_file())?;
    if let Some(name) = &args.host {
        if command == "ai" {
            return Err("this Mac asks the AI about every Mac: leave out --host".into());
        }
        return remote(&config, name, &args.rest);
    }
    let mut progress = |message: &str| eprintln!("... {message}");
    match command.as_str() {
        "scan" => {
            let kinds = kinds(args.kind.as_deref())?;
            be_polite(args.background);
            // More threads finish sooner but cost more in total.
            let threads = if args.background { 1 } else { 2 };
            let file = format!("{}/sizes.json", config.state);
            if args.fresh {
                let _ = std::fs::remove_file(format!("{}/answers.json", config.state));
                let _ = std::fs::remove_file(&file);
            }
            let (plan, work) = scan(&config, &kinds, Sizes::remembered(file, threads), &mut progress)?;
            save_plan(&config, &plan)?;
            if args.kind.is_none() {
                save_summary(&config, &plan)?;
            }
            progress(&format!("{} items; read {} folders, {} unchanged", work.items, work.measured, work.reused));
            if !args.quiet {
                print(args.json, &plan, || render::plan(&plan))?;
            }
            Ok(0)
        }
        "show" => {
            let plan = load_plan(&config, "latest")?;
            let id = rest.first().map_or("that item", String::as_str);
            let item = plan.items.iter().find(|i| i.id == id).ok_or_else(|| format!("{id} is not in the latest scan"))?;
            print(args.json, item, || render::item(item))?;
            Ok(0)
        }
        "advise" => {
            let plan = match rest.first() {
                Some(file) => read_json(file)?,
                None => load_plan(&config, "latest")?,
            };
            let result = advise(&config, &plan, args.language.as_deref().unwrap_or("English"), &mut progress)?;
            print(args.json, &result, || render::advised(&plan, &result))?;
            Ok(i32::from(result.problem.is_some()))
        }
        "ai" => {
            let file = config::config_file();
            let wish = || serde_json::from_reader::<_, Wish>(std::io::stdin().lock().take(64 * 1024)).map_err(|e| format!("the AI's settings: {e}"));
            let now = config.ai.as_ref();
            let result = match rest.first().map(String::as_str) {
                Some("models") => ai::models(now, &wish()?),
                Some("connect") => ai::connect(&file, now, &wish()?, try_out).map(|()| vec![]),
                Some("disconnect") => ai::disconnect(&file, now).map(|()| vec![]),
                _ => return Err("usage: disk-manager ai models|connect|disconnect".into()),
            };
            let answer = match result {
                Ok(models) => Answer { models, problem: None },
                Err(problem) => Answer { models: vec![], problem: Some(problem) },
            };
            print(args.json, &answer, || answer.problem.as_ref().map_or_else(|| if answer.models.is_empty() { "Done.".into() } else { answer.models.join("\n") }, |p| p.to_string()))?;
            Ok(i32::from(answer.problem.is_some()))
        }
        "clean" => {
            let Some((plan_id, ids)) = rest.split_first().filter(|(_, ids)| !ids.is_empty()) else {
                return Err("usage: disk-manager clean <plan> <id>...".into());
            };
            if plan_id == "latest" {
                return Err("name the plan the person saw: `latest` may be a newer one".into());
            }
            let plan = load_plan(&config, plan_id)?;
            let mut unique: Vec<String> = Vec::new();
            for id in ids {
                if !unique.contains(id) {
                    unique.push(id.clone());
                }
            }
            if !args.confirmed {
                if !std::io::stdin().is_terminal() {
                    return Err("nothing was deleted: show the items to a person, then pass --confirmed".into());
                }
                let chosen: Vec<&Item> = plan.items.iter().filter(|i| unique.contains(&i.id) && refuse(&plan, i, args.discard).is_none()).collect();
                if chosen.is_empty() {
                    return Err("none of these can be deleted: see `disk-manager show <id>`".into());
                }
                println!("{}", chosen.iter().map(|i| render::item(i)).collect::<Vec<_>>().join("\n\n"));
                if chosen.iter().any(|i| needs_discard(i)) {
                    println!("\nUnsaved work in it will be backed up first.");
                }
                print!("\nDelete {} item(s), {}? Type yes: ", chosen.len(), size_text(total(chosen.iter().copied())));
                let _ = std::io::stdout().flush();
                let mut answer = String::new();
                std::io::stdin().read_line(&mut answer).map_err(|e| e.to_string())?;
                if answer.trim() != "yes" {
                    println!("Nothing was deleted.");
                    return Ok(1);
                }
            }
            be_polite(false);
            let result = clean(&config, &plan, &unique, args.discard, &mut progress)?;
            print(args.json, &result, || render::cleaned(&result))?;
            Ok(i32::from(result.outcomes.iter().any(|o| o.status != "deleted")))
        }
        "log" => {
            let text = rest.join(" ").to_lowercase();
            let mut found: VecDeque<LogEntry> = VecDeque::new();
            each_log(&config, |mut e| {
                // The end of a delete replaces its start. A start that stays was cut short.
                if e.event == "start" {
                    e.event = "unfinished".into();
                } else {
                    found.retain(|f| f.event != "unfinished" || f.plan != e.plan || f.item.id != e.item.id);
                }
                let matches = || serde_json::to_string(&e.item).is_ok_and(|item| item.to_lowercase().contains(&text));
                if text.is_empty() || matches() {
                    found.push_back(e);
                    if found.len() > 20 {
                        found.pop_front();
                    }
                }
            });
            print(args.json, &found, || if found.is_empty() { "Nothing found.".into() } else { found.iter().map(log_text).collect::<Vec<_>>().join("\n\n") })?;
            Ok(0)
        }
        "status" => {
            let (free, size) = disk_space()?;
            let (mut day, mut week) = (None, None);
            each_sample(&config, |s| {
                let age = parse_iso(&s.at).map_or(0, |at| now() - at);
                if age >= DAY {
                    day = Some(s.free);
                }
                if age >= 7 * DAY {
                    week = Some(s.free);
                }
            });
            let change = |then: Option<i64>| match then {
                None => "not recorded yet".to_string(),
                Some(then) => format!("{}{}", if free >= then { '+' } else { '-' }, gib((free - then).abs())),
            };
            let data = json!({ "free": free, "total": size, "dayAgo": day, "weekAgo": week });
            print(args.json, &data, || format!("{} free of {}\nsince yesterday: {}\nsince last week: {}", gib(free), gib(size), change(day), change(week)))?;
            Ok(0)
        }
        "sample" => {
            save_sample(&config, &Sample { at: iso(now()), free: disk_space()?.0 })?;
            Ok(0)
        }
        "timer" => {
            let on = match rest.first().map(String::as_str) {
                Some("on") => true,
                Some("off") => false,
                _ => return Err("usage: disk-manager timer on|off".into()),
            };
            println!("{}", timer::set(on)?);
            Ok(0)
        }
        _ => Err(format!("unknown command {command}")),
    }
}

fn log_text(e: &LogEntry) -> String {
    let freed = e.freed.map(|f| format!(", freed {}", gib(f.max(0)))).unwrap_or_default();
    let error = e.error.as_ref().map(|e| format!(": {e}")).unwrap_or_default();
    let backup = e.backup.as_ref().map(|b| format!(", backup {}", tilde(b))).unwrap_or_default();
    format!("{}  {}{freed}{error}{backup}\n{}", e.at.get(..16).unwrap_or(&e.at), e.event, render::item(&e.item))
}

fn main() {
    stop_together();
    let code = run().unwrap_or_else(|error| {
        eprintln!("disk-manager: {error}");
        1
    });
    std::process::exit(code);
}
