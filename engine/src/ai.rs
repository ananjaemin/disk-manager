//! Talks to the AI that a person has set up, and sets it up. Its key lives in the keychain, or in a file
//! that the person names in the config.

use crate::config::{Ai, save_ai};
use crate::process::cmd;
use crate::say;
use crate::text::Text;
use crate::util::tilde;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// The name of the key in the keychain. The account is the server, so a key goes only to where it belongs.
const SERVICE: &str = "Disk Manager AI";
const SECURITY: &str = "/usr/bin/security";

/// Problems are sentences, so the app can show them in its language.
pub type Said<T> = std::result::Result<T, Text>;

/// What a person has entered.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Wish {
    pub url: String,
    #[serde(default)]
    pub model: String,
    /// Empty keeps the key that is already used with the same server.
    #[serde(default)]
    pub key: String,
}

#[derive(Default, Serialize)]
pub struct Answer {
    pub models: Vec<String>,
    pub problem: Option<Text>,
}

/// The models to choose from.
pub fn models(now: Option<&Ai>, wish: &Wish) -> Said<Vec<String>> {
    let (ai, given) = plan(now, wish)?;
    let base = ai.url.strip_suffix("/chat/completions").or(ai.url.strip_suffix("/messages")).unwrap_or(&ai.url);
    // Anthropic gives 20 at a time without a limit.
    let url = format!("{base}/models{}", if ai.anthropic() { "?limit=1000" } else { "" });
    let answer = match send(&url, &secret(&ai, given)?, ai.anthropic(), None, 30) {
        // Some servers have no such list. The name can still be typed.
        Err(e) if e.args.first().is_some_and(|status| status == "404") => return Ok(vec![]),
        answer => answer?,
    };
    let mut found: Vec<&Value> = answer["data"].as_array().into_iter().flatten().collect();
    // Anthropic's come newest first, OpenAI's in no order.
    found.sort_by_key(|m| std::cmp::Reverse(m["created"].as_i64()));
    let names = found.iter().filter_map(|m| m["id"].as_str());
    Ok(names.filter(|name| talks(name)).map(str::to_string).collect())
}

/// OpenAI lists models for pictures and sound next to those that can answer a question.
fn talks(model: &str) -> bool {
    const OTHERS: [&str; 12] =
        ["embed", "whisper", "tts", "audio", "realtime", "transcribe", "image", "dall-e", "sora", "moderation", "codex", "deep-research"];
    !OTHERS.iter().any(|other| model.contains(other))
}

/// Tries the AI with an example, and only when that works saves it. `file` is the config.
pub fn connect(file: &str, now: Option<&Ai>, wish: &Wish, try_out: impl FnOnce(&Ai, &Option<String>) -> Said<()>) -> Said<()> {
    let (mut ai, given) = plan(now, wish)?;
    if ai.model.is_empty() {
        return Err(say!("no model was chosen"));
    }
    let key = secret(&ai, given.clone())?;
    try_out(&ai, &key)?;
    let server = server(&ai.url)?;
    if let Some(key) = given {
        keep(&server, &key)?;
        (ai.keychain, ai.key_file) = (true, None);
    }
    if let Err(e) = save_ai(file, Some(&ai)) {
        // Settings that stay as they were need no new key.
        if ai.keychain {
            forget(&ai, now.filter(|old| old.keychain).and_then(|old| self::server(&old.url).ok()).as_deref());
        }
        return Err(e.into());
    }
    if let Some(old) = now {
        forget(old, Some(&server));
    }
    Ok(())
}

pub fn disconnect(file: &str, now: Option<&Ai>) -> Said<()> {
    save_ai(file, None)?;
    if let Some(old) = now {
        forget(old, None);
    }
    Ok(())
}

/// The settings that a wish leads to, and the key that came with it.
fn plan(now: Option<&Ai>, wish: &Wish) -> Said<(Ai, Option<String>)> {
    let mut url = wish.url.trim().trim_end_matches('/').to_string();
    if url.ends_with("/v1") {
        url += "/chat/completions";
    }
    let server = server(&url)?;
    if !url.ends_with("/chat/completions") && !url.ends_with("/messages") {
        return Err(say!("the address must end in /chat/completions or /messages"));
    }
    let key = wish.key.trim();
    if !key.bytes().all(|b| b.is_ascii_graphic()) {
        return Err(say!("the key has a space or a letter that no key has"));
    }
    // `security` reads lines of up to 4096 bytes, and the key takes two for each letter.
    if key.len() > 1800 {
        return Err(say!("the key is too long for the keychain"));
    }
    let same = now.filter(|now| key.is_empty() && self::server(&now.url).is_ok_and(|s| s == server));
    let ai = Ai { url, model: wish.model.trim().into(), key_file: same.and_then(|s| s.key_file.clone()), keychain: same.is_some_and(|s| s.keychain) };
    Ok((ai, Some(key.to_string()).filter(|k| !k.is_empty())))
}

/// The server of an address, such as `api.openai.com`. What is sent must not be readable on the way.
fn server(url: &str) -> Said<String> {
    let refuse = || say!("the AI's address must start with https://, or be on this Mac");
    let (scheme, rest) = url.split_once("://").ok_or_else(refuse)?;
    let server = rest.split(['/', '?', '#']).next().unwrap_or("").to_ascii_lowercase();
    let digits = |port: &str| port.bytes().all(|b| b.is_ascii_digit());
    let (host, port) = server.split_once(':').unwrap_or((&server, ""));
    let local = scheme == "http" && ["127.0.0.1", "localhost"].contains(&host);
    let plain = match server.strip_prefix('[').and_then(|rest| rest.split_once(']')) {
        Some((ip, port)) => !ip.is_empty() && ip.bytes().all(|b| b.is_ascii_hexdigit() || b".:".contains(&b)) && digits(port.strip_prefix(':').unwrap_or(port)),
        None => !host.is_empty() && host.bytes().all(|b| b.is_ascii_alphanumeric() || b".-_".contains(&b)) && digits(port),
    };
    if !(scheme == "https" || local) || !plain || url.contains('@') || url.contains(|c: char| c.is_control() || c.is_whitespace()) {
        return Err(refuse());
    }
    Ok(server)
}

impl Ai {
    fn anthropic(&self) -> bool {
        self.url.ends_with("/messages")
    }

    /// Known by its port.
    pub fn ollama(&self) -> bool {
        self.url.contains(":11434/")
    }
}

/// The key to use: the one just given, or the saved one.
pub fn secret(ai: &Ai, given: Option<String>) -> Said<Option<String>> {
    if given.is_some() {
        return Ok(given);
    }
    if ai.keychain {
        return find(&server(&ai.url)?).map(Some);
    }
    let Some(file) = &ai.key_file else { return Ok(None) };
    let key = std::fs::read_to_string(file).map_err(|e| format!("{}: {e}", tilde(file)))?;
    Ok(Some(key.trim().to_string()))
}

/// Read by Apple's own `security`. macOS ties a key to the program that saved it, and this program changes
/// with every update, so with a key of its own it would ask for the login password each time.
fn find(server: &str) -> Said<String> {
    let (ended, text) = cmd(SECURITY, &["find-generic-password", "-s", SERVICE, "-a", server, "-w"]).output();
    let key = text.trim();
    if ended.code != Some(0) || key.is_empty() {
        return Err(say!("the key for {} could not be read from the keychain", server));
    }
    Ok(key.to_string())
}

fn keep(server: &str, key: &str) -> Said<()> {
    let hex: String = key.bytes().map(|b| format!("{b:02x}")).collect();
    // Through the pipe: arguments of a program can be read by all others.
    let line = format!("add-generic-password -U -s \"{SERVICE}\" -a \"{server}\" -X {hex}\n");
    cmd(SECURITY, &["-i"]).input(line.into_bytes()).output();
    // What counts is whether it can be read again.
    match find(server) {
        Ok(found) if found == key => Ok(()),
        _ => Err(say!("the key could not be saved in the keychain")),
    }
}

/// Removes the key of settings that are gone, unless its server is still used.
fn forget(old: &Ai, used: Option<&str>) {
    if let Ok(server) = server(&old.url)
        && old.keychain
        && used != Some(&server)
    {
        cmd(SECURITY, &["delete-generic-password", "-s", SERVICE, "-a", &server]).output();
    }
}

/// One question to an OpenAI-compatible (`/chat/completions`) or Anthropic (`/messages`) address.
pub fn ask(ai: &Ai, key: &Option<String>, system: &str, question: &str) -> Said<String> {
    let mut body = if ai.anthropic() {
        json!({ "model": ai.model, "max_tokens": 16_000, "system": system, "messages": [{ "role": "user", "content": question }] })
    } else {
        json!({ "model": ai.model, "messages": [{ "role": "system", "content": system }, { "role": "user", "content": question }] })
    };
    if ai.ollama() {
        // Small models forget the form otherwise. Not every other server knows this.
        body["response_format"] = json!({ "type": "json_object" });
    }
    let answer = send(&ai.url, key, ai.anthropic(), Some(body), 280)?;
    let parts = answer["content"].as_array().into_iter().flatten().filter_map(|part| part["text"].as_str());
    let said = answer["choices"][0]["message"]["content"].as_str().map_or_else(|| parts.collect(), str::to_string);
    if said.is_empty() { Err(say!("the AI gave an empty answer")) } else { Ok(said) }
}

fn send(url: &str, key: &Option<String>, anthropic: bool, body: Option<Value>, seconds: u32) -> Said<Value> {
    let server = server(url)?;
    // Everything goes in through the pipe: arguments of a program can be read by all others.
    let mut settings = vec![("url", url.to_string())];
    if let Some(body) = body {
        settings.extend([("header", "content-type: application/json".into()), ("data-raw", body.to_string())]);
    }
    if let Some(key) = key {
        settings.push(("header", format!("authorization: Bearer {key}")));
        if anthropic {
            settings.push(("header", format!("x-api-key: {key}")));
        }
    }
    if anthropic {
        settings.push(("header", "anthropic-version: 2023-06-01".into()));
    }
    let input: String = settings.iter().map(|(name, value)| format!("{name} = \"{}\"\n", value.replace('\\', "\\\\").replace('"', "\\\""))).collect();
    let time = seconds.to_string();
    // No redirects: the key and the names go to this server and no other.
    let (ended, text) = cmd("/usr/bin/curl", &["-q", "-sS", "--noproxy", "localhost,127.0.0.1", "--max-time", &time, "--write-out", "\n%{http_code}", "--config", "-"]).input(input.into_bytes()).minutes(5).output();
    if ended.code != Some(0) {
        return Err(say!("{} cannot be reached: {}", server, ended.stderr.trim()));
    }
    let (text, status) = text.trim_end().rsplit_once('\n').unwrap_or(("", text.trim_end()));
    let answer: Value = serde_json::from_str(text).unwrap_or_default();
    if status == "200" {
        return Ok(answer);
    }
    let why = answer["error"]["message"].as_str().or(answer["error"].as_str()).unwrap_or("no reason given");
    // Some servers repeat the key that they refuse.
    let why = short(&key.as_ref().filter(|k| !k.is_empty()).map_or(why.to_string(), |k| why.replace(k.as_str(), "…")), 200);
    Err(match status {
        "401" | "403" => say!("{} did not accept the key: {}", server, why),
        _ => say!("the AI refused ({}): {}", status, why),
    })
}

pub fn short(text: &str, most: usize) -> String {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if text.chars().count() <= most { text } else { text.chars().take(most - 1).chain(['…']).collect() }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wish(url: &str, key: &str) -> Wish {
        Wish { url: url.into(), model: "m".into(), key: key.into() }
    }

    #[test]
    fn a_key_never_travels_unprotected() {
        for url in ["http://example.com/v1/messages", "http://127.0.0.1.example.com/v1/messages", "http://localhost:80@example.com/v1/messages", "ftp://x",
            "https:///v1/messages", "https://a b/v1/messages", "https://x\\y/v1/messages", "https://x\"/v1/messages", "https://[::1].example/v1/messages", "https://a:b/v1/messages", "http://localhost#.example.com\n/v1/messages"] {
            assert!(server(url).unwrap_err().to_string().contains("https://"), "{url}");
            assert!(send(url, &None, false, None, 1).unwrap_err().to_string().contains("https://"), "{url}");
        }
        assert_eq!(server("http://127.0.0.1:11434/v1/chat/completions").unwrap(), "127.0.0.1:11434");
        for (url, own) in [("https://gpu_box.example:8443/v1/messages", "gpu_box.example:8443"), ("https://[2001:db8::1]:8443/v1/messages", "[2001:db8::1]:8443")] {
            assert_eq!(server(url).unwrap(), own);
        }
        assert_eq!(server("https://API.example.com/v1/messages").unwrap(), "api.example.com");
    }

    #[test]
    fn a_saved_key_is_used_again_only_with_its_own_server() {
        let now = Ai { url: "https://a.example/v1/messages".into(), model: "old".into(), key_file: Some("/key".into()), keychain: true };
        let (same, given) = plan(Some(&now), &wish("https://a.example/v1/chat/completions", "")).unwrap();
        assert_eq!((same.keychain, same.key_file.as_deref(), given), (true, Some("/key"), None));
        for (url, key) in [("https://b.example/v1/messages", ""), ("https://a.example:444/v1/messages", ""), ("https://a.example/v1/messages", " new ")] {
            let (ai, given) = plan(Some(&now), &wish(url, key)).unwrap();
            assert_eq!((ai.keychain, ai.key_file, given.as_deref().unwrap_or("")), (false, None, key.trim()), "{url}");
        }
    }

    #[test]
    fn addresses_are_completed_and_strange_ones_refused() {
        assert_eq!(plan(None, &wish(" http://localhost:1234/v1/ ", "")).unwrap().0.url, "http://localhost:1234/v1/chat/completions");
        assert!(plan(None, &wish("https://a.example/", "")).unwrap_err().to_string().contains("/messages"));
        assert!(plan(None, &wish("https://a.example/v1", "a\nb")).is_err());
        assert!(plan(None, &wish("https://a.example/v1", &"k".repeat(1801))).unwrap_err().to_string().contains("too long"));
    }

    #[test]
    fn only_models_that_can_talk_are_offered() {
        let names = ["gpt-x-mini", "gpt-image-1", "text-embedding-3", "claude-x", "qwen:1.5b", "gpt-audio"];
        assert_eq!(names.into_iter().filter(|n| talks(n)).collect::<Vec<_>>(), ["gpt-x-mini", "claude-x", "qwen:1.5b"]);
    }
}
