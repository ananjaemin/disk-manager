use crate::util::{Result, exists, expand, home, is_inside, real, tilde, write_private};
use serde::de::{Deserializer, MapAccess, Visitor};
use serde::{Deserialize, Serialize};
use serde_json::value::RawValue;
use std::collections::BTreeMap;

#[derive(Clone, Debug, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct IdleDays {
    pub worktree: i64,
    pub device: i64,
    pub runtime: i64,
}

impl Default for IdleDays {
    fn default() -> Self {
        IdleDays { worktree: 3, device: 30, runtime: 60 }
    }
}

#[derive(Clone, Debug, Deserialize)]
pub struct Host {
    pub ssh: String,
    pub command: String,
}

/// An AI that gives opinions. Without it nothing leaves this Mac for one.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Ai {
    /// The full address, ending in `/chat/completions` or `/messages`.
    pub url: String,
    pub model: String,
    /// A file that holds only the key.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub key_file: Option<String>,
    /// The key is in the keychain, under the server's name. The app saves it there.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub keychain: bool,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
pub struct Config {
    /// Folders searched for git repositories, up to three levels deep.
    pub repo_roots: Vec<String>,
    /// Folders whose config and scripts may name a simulator, emulator or path in use.
    pub reference_roots: Vec<String>,
    /// Commands that mean automated tests are running, so simulators must not be touched.
    pub busy_commands: Vec<String>,
    /// Untracked files that tools leave behind and nobody needs. Matched against the file name.
    pub noise: Vec<String>,
    /// Paths that are never offered.
    pub protect: Vec<String>,
    /// Days without activity before something stops counting as recent work.
    pub idle_days: IdleDays,
    /// Other Macs, reached over SSH. `command` starts disk-manager there.
    pub hosts: BTreeMap<String, Host>,
    pub ai: Option<Ai>,
    /// Plans, the log and backups. Not a setting.
    #[serde(skip)]
    pub state: String,
}

impl Default for Config {
    fn default() -> Self {
        let list = |items: &[&str]| items.iter().map(|s| s.to_string()).collect();
        Config {
            repo_roots: list(&["~/Developer", "~/Projects", "~/projects", "~/src", "~/code", "~/.t3/worktrees"]),
            reference_roots: vec![],
            busy_commands: list(&["xcodebuild test", "maestro.cli"]),
            noise: list(&["^\\.watchman-cookie-", "^\\.DS_Store$"]),
            protect: vec![],
            idle_days: IdleDays::default(),
            hosts: BTreeMap::new(),
            ai: None,
            state: std::env::var("DISK_MANAGER_STATE").unwrap_or_else(|_| home(".local/state/disk-manager")),
        }
    }
}

pub fn config_file() -> String {
    let base = std::env::var("XDG_CONFIG_HOME").unwrap_or_else(|_| home(".config"));
    format!("{base}/disk-manager/config.json")
}

/// The real path of the longest part that exists, so a missing folder is still compared correctly.
fn settle(p: &str) -> String {
    let p = expand(p);
    if let Some(found) = real(&p) {
        return found;
    }
    let absolute = std::path::absolute(&p).ok().and_then(|a| a.into_os_string().into_string().ok()).unwrap_or(p);
    absolute.trim_end_matches('/').to_string()
}

pub fn load(file: &str) -> Result<Config> {
    let mut config: Config = if exists(file) {
        let text = std::fs::read(file).map_err(|e| format!("{file}: {e}"))?;
        serde_json::from_slice(&text).map_err(|e| format!("{file}: {e}"))?
    } else {
        Config::default()
    };
    for list in [&mut config.repo_roots, &mut config.reference_roots, &mut config.protect] {
        let mut paths: Vec<String> = Vec::with_capacity(list.len());
        for p in list.iter().map(|p| settle(p)) {
            if !paths.contains(&p) {
                paths.push(p);
            }
        }
        *list = paths;
    }
    // Missing reference folders stay, so the search reports that it was incomplete. Missing protected
    // paths stay too: a typo must not silently drop protection.
    config.repo_roots.retain(|p| exists(p));
    if let Some(file) = config.ai.as_mut().and_then(|ai| ai.key_file.as_mut()) {
        *file = expand(file);
    }
    Ok(config)
}

/// The settings as a person wrote them: every value letter by letter, in its place.
struct Written(Vec<(String, String)>);

impl<'de> Deserialize<'de> for Written {
    fn deserialize<D: Deserializer<'de>>(from: D) -> std::result::Result<Written, D::Error> {
        struct Entries;
        impl<'de> Visitor<'de> for Entries {
            type Value = Written;
            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("settings")
            }
            fn visit_map<M: MapAccess<'de>>(self, mut map: M) -> std::result::Result<Written, M::Error> {
                let mut all = Vec::new();
                while let Some((name, value)) = map.next_entry::<String, Box<RawValue>>()? {
                    all.push((name, value.get().to_string()));
                }
                Ok(Written(all))
            }
        }
        from.deserialize_map(Entries)
    }
}

/// Changes only `ai` in the config, or takes it out.
pub fn save_ai(file: &str, ai: Option<&Ai>) -> Result<()> {
    let fail = |e: serde_json::Error| format!("{file}: {e}");
    // It may be a link into a folder of settings that is kept in git.
    let file = &real(file).unwrap_or_else(|| file.to_string());
    let Written(mut all) = if exists(file) { serde_json::from_slice(&std::fs::read(file).map_err(|e| format!("{file}: {e}"))?).map_err(fail)? } else { Written(vec![]) };
    match ai {
        None => all.retain(|(name, _)| name != "ai"),
        Some(ai) => {
            let ai = Ai { key_file: ai.key_file.as_deref().map(tilde), ..ai.clone() };
            let text = serde_json::to_string_pretty(&ai).map_err(fail)?.replace('\n', "\n  ");
            match all.iter_mut().find(|(name, _)| name == "ai") {
                Some(old) => old.1 = text,
                None => all.push(("ai".into(), text)),
            }
        }
    }
    let lines: Vec<String> = all.iter().map(|(name, value)| format!("\n  {}: {value}", serde_json::json!(name))).collect();
    write_private(file, format!("{{{}\n}}\n", lines.join(",")).as_bytes())
}

impl Config {
    /// True when deleting `target` would touch a protected path, in either direction.
    pub fn protects(&self, target: &str) -> bool {
        self.protect.iter().any(|p| is_inside(target, p) || is_inside(p, target))
    }

    pub fn noise(&self) -> Result<Vec<regex_lite::Regex>> {
        self.noise.iter().map(|n| regex_lite::Regex::new(n).map_err(|e| format!("noise {n}: {e}"))).collect()
    }
}
