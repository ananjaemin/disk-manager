//! Asks an AI what an item was for and whether it can go. An opinion is shown next to the facts and
//! changes nothing else: not the verdict, not what is ticked, not what may be deleted.
//!
//! Only names go out: paths, titles of commits, pull requests and sessions, file names and reasons.
//! No file is opened for it.

use crate::config::{Ai, Config};
use crate::process::cmd;
use crate::types::{Item, Kind, Plan, Verdict};
use crate::util::{DAY, MIB, Result, exists, hash, idle_days, now, read_json, tilde, write_private};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;

const PROMPT: &str = include_str!("advise.txt");
const BATCH: usize = 20;
const KEEP: i64 = 14 * DAY;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Advice {
    Delete,
    Keep,
    Look,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Opinion {
    pub what: String,
    pub advice: Advice,
    pub why: String,
}

#[derive(Serialize, Deserialize)]
struct Kept {
    /// The facts it was formed on. Other facts need another opinion.
    facts: String,
    at: i64,
    opinion: Opinion,
}

#[derive(Default, Serialize)]
pub struct Advised {
    pub model: String,
    pub opinions: BTreeMap<String, Opinion>,
    /// Items that were asked about now. The others were remembered.
    pub asked: usize,
    pub problem: Option<String>,
}

pub fn advise(config: &Config, plan: &Plan, language: &str, progress: &mut dyn FnMut(&str)) -> Result<Advised> {
    let ai = config.ai.as_ref().ok_or("no AI is set up: see `ai` in the README")?;
    let file = format!("{}/opinions.json", config.state);
    let remembered = || -> BTreeMap<String, Kept> { if exists(&file) { read_json(&file).unwrap_or_default() } else { BTreeMap::new() } };
    let mut kept = remembered();
    kept.retain(|_, k| (0..KEEP).contains(&(now() - k.at)));

    let mut result = Advised { model: ai.model.clone(), ..Advised::default() };
    let mut open: Vec<(&Item, String, Value)> = Vec::new();
    // Nobody can delete what is in use, so it needs no opinion.
    for item in plan.items.iter().filter(|i| i.verdict != Verdict::Blocked && i.size.max >= MIB) {
        let facts = facts(item);
        let print = hash(&(PROMPT, &ai.model, language, &facts));
        match kept.get(&key(plan, &item.id)).filter(|k| k.facts == print) {
            Some(k) => drop(result.opinions.insert(item.id.clone(), k.opinion.clone())),
            None => open.push((item, print, facts)),
        }
    }
    let batches = open.len().div_ceil(BATCH);
    for (n, batch) in open.chunks(BATCH).enumerate() {
        progress(&format!("asking {} about {} items ({} of {batches})", ai.model, batch.len(), n + 1));
        let items: Vec<Value> = batch.iter().map(|(item, _, facts)| with_size(item, facts)).collect();
        let answer = ask(ai, &json!({ "language": language, "items": items }).to_string());
        let answer = match answer.and_then(|text| read(&text, batch.iter().map(|(item, ..)| *item))) {
            Ok(answer) => answer,
            Err(e) => {
                result.problem = Some(e);
                break;
            }
        };
        for (item, print, _) in batch {
            if let Some(opinion) = answer.get(&item.id) {
                result.asked += 1;
                result.opinions.insert(item.id.clone(), opinion.clone());
                kept.insert(key(plan, &item.id), Kept { facts: print.clone(), at: now(), opinion: opinion.clone() });
            }
        }
        // Another Mac's items may have been answered meanwhile.
        for (key, other) in remembered() {
            if kept.get(&key).is_none_or(|own| own.at < other.at) && (0..KEEP).contains(&(now() - other.at)) {
                kept.insert(key, other);
            }
        }
        write_private(&file, &serde_json::to_vec(&kept).map_err(|e| e.to_string())?)?;
    }
    Ok(result)
}

/// Two Macs can have the same item.
fn key(plan: &Plan, id: &str) -> String {
    format!("{} {id}", plan.machine)
}

/// What the AI gets to know. Things that change by themselves are left out or made coarse, so an
/// opinion holds until something about the item really changes.
fn facts(item: &Item) -> Value {
    let activity = match idle_days(item.last_activity.as_ref().map(|a| a.at.as_str()), now()) {
        None => "unknown",
        Some(0) => "in the last day",
        Some(1..7) => "in the last week",
        Some(7..30) => "in the last month",
        Some(_) => "more than a month ago",
    };
    let timed = |key: &str| ["last activity", "last used", "used today", "used in the last"].iter().any(|t| key.starts_with(t));
    let reasons: Vec<String> = item.reasons.iter().filter(|r| !timed(&r.key)).map(|r| r.to_string()).collect();
    let mut history: Vec<String> = Vec::new();
    for h in &item.history {
        // Session counts grow while nothing else changes.
        let line = if h.title.ends_with(" sessions") || h.title == "1 session" { format!("{} was used here", h.source) } else { format!("{}: {}", h.source, h.title) };
        if !history.contains(&line) && history.len() < 6 {
            history.push(line);
        }
    }
    let mut facts = json!({
        "id": item.id, "kind": item.kind, "name": item.name, "what": item.what.to_string(), "path": item.path.as_deref().map(tilde),
        "checked": if item.verdict == Verdict::Ready { "safe to delete" } else { "needs a look" },
        "reasons": reasons, "activity": activity, "restore": item.recovery.to_string(), "history": history,
        "loses": item.loses.iter().take(15).collect::<Vec<_>>(), "losesCount": item.loses.len(),
    });
    if item.kind == Kind::Worktree {
        for name in ["commits", "unpushed", "merged"] {
            facts[name] = item.facts.get(name).cloned().unwrap_or_default();
        }
    }
    facts
}

fn with_size(item: &Item, facts: &Value) -> Value {
    let mut facts = facts.clone();
    facts["freesGB"] = json!((item.size.min.unwrap_or(0) as f64 / 1e8).round() / 10.0);
    facts
}

/// Keeps only answers about items that were asked about, in the form that was asked for.
fn read<'a>(text: &str, asked: impl Iterator<Item = &'a Item>) -> Result<BTreeMap<String, Opinion>> {
    #[derive(Deserialize)]
    struct Answer {
        opinions: Vec<Value>,
    }
    let json = text.find('{').zip(text.rfind('}')).and_then(|(a, b)| text.get(a..=b)).unwrap_or("");
    let answer: Answer = serde_json::from_str(json).map_err(|_| "the AI did not answer in the form it was asked for")?;
    let mut given: BTreeMap<String, Opinion> = BTreeMap::new();
    for value in answer.opinions {
        if let (Some(id), Ok(o)) = (value["id"].as_str(), serde_json::from_value::<Opinion>(value.clone())) {
            given.insert(id.to_string(), Opinion { what: short(&o.what, 80), advice: o.advice, why: short(&o.why, 400) });
        }
    }
    let mut found = BTreeMap::new();
    for item in asked {
        if let Some(mut opinion) = given.remove(&item.id) {
            // Whatever it says: files that are saved nowhere need a person's eyes.
            let unsaved = item.kind == Kind::Worktree && item.loses.iter().any(|l| !l.starts_with("ignored: "));
            if unsaved && opinion.advice == Advice::Delete {
                opinion.advice = Advice::Look;
            }
            found.insert(item.id.clone(), opinion);
        }
    }
    Ok(found)
}

fn short(text: &str, most: usize) -> String {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if text.chars().count() <= most { text } else { text.chars().take(most - 1).chain(['…']).collect() }
}

/// One request to an OpenAI-compatible (`/chat/completions`) or Anthropic (`/messages`) address.
fn ask(ai: &Ai, question: &str) -> Result<String> {
    let host = ai.url.split_once("://").map_or("", |(_, rest)| rest.split(['/', ':']).next().unwrap_or(""));
    let local = ai.url.starts_with("http://") && ["127.0.0.1", "localhost"].contains(&host);
    if !(ai.url.starts_with("https://") || local) || ai.url.contains(['@', '\n']) {
        return Err("the AI's address must start with https://, or be on this Mac".into());
    }
    let anthropic = ai.url.ends_with("/messages");
    let body = if anthropic {
        json!({ "model": ai.model, "max_tokens": 16_000, "system": PROMPT, "messages": [{ "role": "user", "content": question }] })
    } else {
        json!({ "model": ai.model, "messages": [{ "role": "system", "content": PROMPT }, { "role": "user", "content": question }] })
    };
    // Everything goes in through the pipe: arguments of a program can be read by all others.
    let mut settings = vec![("url", ai.url.clone()), ("header", "content-type: application/json".into()), ("data-raw", body.to_string())];
    if let Some(file) = &ai.key_file {
        let secret = std::fs::read_to_string(file).map_err(|e| format!("{}: {e}", tilde(file)))?;
        let secret = secret.trim();
        settings.push(("header", format!("authorization: Bearer {secret}")));
        if anthropic {
            settings.push(("header", format!("x-api-key: {secret}")));
        }
    }
    if anthropic {
        settings.push(("header", "anthropic-version: 2023-06-01".into()));
    }
    let input: String = settings.iter().map(|(name, value)| format!("{name} = \"{}\"\n", value.replace('\\', "\\\\").replace('"', "\\\""))).collect();
    let (ended, text) = cmd("/usr/bin/curl", &["-q", "-sS", "--max-time", "280", "--write-out", "\n%{http_code}", "--config", "-"]).input(input.into_bytes()).minutes(5).output();
    if ended.code != Some(0) {
        return Err(format!("the AI could not be reached: {}", ended.stderr.trim()));
    }
    let (text, status) = text.trim_end().rsplit_once('\n').unwrap_or((&text, ""));
    let answer: Value = serde_json::from_str(text).unwrap_or_default();
    if status != "200" {
        let why = answer["error"]["message"].as_str().or(answer["error"].as_str()).unwrap_or("no reason given");
        return Err(format!("the AI refused ({status}): {}", short(why, 200)));
    }
    let parts = answer["content"].as_array().into_iter().flatten().filter_map(|part| part["text"].as_str());
    let said = answer["choices"][0]["message"]["content"].as_str().map_or_else(|| parts.collect(), str::to_string);
    if said.is_empty() { Err("the AI gave an empty answer".into()) } else { Ok(said) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::say;
    use crate::types::{Action, Size};

    fn item(id: &str, loses: &[&str]) -> Item {
        Item {
            id: id.into(), kind: Kind::Worktree, group: "worktree".into(), name: "n".into(), path: None, size: Size { min: Some(1), max: 2 * MIB }, what: say!("Android emulator"),
            last_activity: None, verdict: Verdict::Check, reasons: vec![say!("last used {} day(s) ago", 3), say!("no merged pull request found")], recovery: say!("Not needed. The app makes a new one."),
            loses: loses.iter().map(|l| l.to_string()).collect(), history: vec![], facts: Default::default(), fingerprint: "f".into(), action: Action::Runtime { id: "x".into() },
        }
    }

    #[test]
    fn answers_are_taken_only_for_what_was_asked_and_never_wave_unsaved_work_through() {
        let text = r#"Sure: {"opinions": [
            {"id": "a", "what": "x", "advice": "delete", "why": "line\n two"}, {"id": "b", "what": "x", "advice": "delete", "why": "y"},
            {"id": "stranger", "what": "x", "advice": "delete", "why": "y"}, {"id": "c", "what": "x", "advice": "rm -rf", "why": "y"}]}"#;
        let items = [item("a", &["ignored: .env"]), item("b", &["M a.txt"]), item("c", &[])];
        let found = read(text, items.iter()).unwrap();
        assert_eq!(found.keys().collect::<Vec<_>>(), ["a", "b"]);
        assert_eq!((found["a"].advice, found["a"].why.as_str(), found["b"].advice), (Advice::Delete, "line two", Advice::Look));
        assert!(read("I cannot do that", items.iter()).is_err());
    }

    #[test]
    fn an_opinion_outlives_time_and_size_but_not_new_facts() {
        let (a, mut later, mut other) = (item("a", &[]), item("a", &[]), item("a", &[]));
        later.reasons[0] = say!("last used {} day(s) ago", 4);
        later.size.max *= 2;
        other.reasons.push(say!("{} uncommitted file(s)", 1));
        assert_eq!(facts(&a), facts(&later));
        assert_ne!(facts(&a), facts(&other));
    }

    #[test]
    fn a_key_never_goes_over_an_open_line() {
        for url in ["http://example.com/v1/messages", "http://127.0.0.1.example.com/v1/messages", "http://localhost:80@example.com/v1/messages", "ftp://x"] {
            let ai = Ai { url: url.into(), model: "m".into(), key_file: None };
            assert!(ask(&ai, "{}").unwrap_err().contains("must start with https"), "{url}");
        }
    }
}
