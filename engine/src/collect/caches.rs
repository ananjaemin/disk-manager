use super::{Context, Judge, item_id};
use crate::facts;
use crate::process::cmd;
use crate::sizes::Need;
use crate::types::{Action, Activity, Item, Kind, Size};
use crate::usage::references;
use crate::util::{DAY, MIB, Result, base, children, exists, hash, home, idle_days, is_dir, iso, parent, real, tilde};
use std::ffi::CStr;
use std::os::unix::fs::MetadataExt;

struct Source {
    root: String,
    /// Offer each child on its own instead of the whole folder.
    each: bool,
    kind: Kind,
    what: &'static str,
    recovery: &'static str,
}

const DOWNLOAD: &str = "Downloaded again when a tool needs it.";

fn sources(user_temp: &str) -> Vec<Source> {
    let one = |root: &str, what, recovery| Source { root: home(root), each: false, kind: Kind::Cache, what, recovery };
    let each = |root: &str, what, recovery| Source { root: home(root), each: true, kind: Kind::Cache, what, recovery };
    let mut all = vec![
        one(".gradle/caches", "Gradle dependency and build cache", "Downloaded and rebuilt. The next Android build is slow once."),
        each("Library/Developer/Xcode/DerivedData", "Xcode build output", "Rebuilt. The next Xcode build is slow once."),
        each("Library/Developer/Xcode/iOS DeviceSupport", "Debug symbols from a connected iPhone", "Copied again when that iPhone is connected."),
        one("Library/Caches/CocoaPods", "CocoaPods downloads", DOWNLOAD),
        one("Library/Caches/org.swift.swiftpm", "Swift package downloads", DOWNLOAD),
        one("Library/Caches/Homebrew", "Homebrew downloads", DOWNLOAD),
        one(".npm/_cacache", "npm downloads", DOWNLOAD),
        one("Library/pnpm/store", "pnpm package store", "Downloaded again. Installed projects keep working."),
        one("Library/Caches/Yarn", "Yarn downloads", DOWNLOAD),
        one(".bun/install/cache", "Bun downloads", DOWNLOAD),
        one(".cache/uv", "uv package downloads", DOWNLOAD),
        one("Library/Caches/pip", "pip downloads", DOWNLOAD),
        one("Library/Caches/go-build", "Go build cache", "Rebuilt by the next Go build."),
        one(".cargo/registry", "Cargo downloads", DOWNLOAD),
        each("Library/Caches/ms-playwright", "Playwright browser", "Run `playwright install` again."),
        one("Library/Caches/Cypress", "Cypress browsers", "Run `cypress install` again."),
    ];
    let models = each(".cache/huggingface/hub", "Hugging Face model or dataset", "Downloaded again, if it is still published and you have access.");
    all.push(Source { kind: Kind::Model, ..models });
    let clones = children(&format!("{}/X", parent(user_temp))).into_iter().filter(|f| f.ends_with(".code_sign_clone"));
    all.extend(clones.map(|root| Source {
        root,
        each: true,
        kind: Kind::Cache,
        what: "Leftover copy of an app that updated itself",
        recovery: "Not needed. The app makes a new one.",
    }));
    all
}

/// The project an Xcode build folder belongs to.
fn workspace(folder: &str) -> Option<String> {
    let info = format!("{folder}/info.plist");
    let text = String::from_utf8_lossy(&std::fs::read(&info).ok()?).into_owned();
    if text.starts_with("<?xml") && !text.contains("&") {
        let value = text.split_once("<key>WorkspacePath</key>")?.1.split_once("<string>")?.1;
        return value.split_once("</string>").map(|(path, _)| path.to_string());
    }
    cmd("/usr/bin/plutil", &["-extract", "WorkspacePath", "raw", &info]).must().ok()
}

fn describe(source: &Source, target: &str) -> String {
    if !source.each {
        return source.what.to_string();
    }
    if source.root.ends_with("DerivedData")
        && let Some(project) = workspace(target)
    {
        let gone = if exists(&project) { "" } else { " (that project is gone)" };
        return format!("{} for {}{gone}", source.what, tilde(&project));
    }
    format!("{}: {}", source.what, base(target))
}

fn user_temp() -> Result<String> {
    const CS_DARWIN_USER_TEMP_DIR: i32 = 65537;
    let mut buffer = [0u8; 1024];
    unsafe { libc::confstr(CS_DARWIN_USER_TEMP_DIR, buffer.as_mut_ptr().cast(), buffer.len()) };
    let path = CStr::from_bytes_until_nul(&buffer).ok().and_then(|p| p.to_str().ok()).unwrap_or("");
    real(path).ok_or_else(|| "cannot find the temporary folder".into())
}

fn is_model(target: &str) -> bool {
    base(target).starts_with("models--") || base(target).starts_with("datasets--")
}

fn model_name(target: &str) -> String {
    let name = base(target);
    name.split_once("--").map_or(name, |(_, rest)| rest).replacen("--", "/", 1)
}

pub fn caches(ctx: &mut Context) -> Result<Vec<Item>> {
    let mut wanted = Vec::new();
    for source in sources(&user_temp()?) {
        let targets = if source.each { children(&source.root) } else { vec![source.root.clone()] };
        let targets: Vec<(String, String)> = targets
            .into_iter()
            .filter(|t| is_dir(t) && (source.kind != Kind::Model || is_model(t)))
            .map(|t| (item_id(source.kind, &t), t))
            .filter(|(id, t)| ctx.wants(id) && !ctx.config.protects(t))
            .collect();
        if !targets.is_empty() {
            wanted.push((source, targets));
        }
    }
    let models = wanted.iter().filter(|(s, _)| s.kind == Kind::Model).flat_map(|(_, t)| t);
    let names: Vec<Vec<String>> = models.map(|(_, target)| vec![model_name(target)]).collect();
    let mut named = references(ctx.config, &names).into_iter();

    let mut items = Vec::new();
    for (source, targets) in wanted {
        for (id, target) in targets {
            let model = source.kind == Kind::Model;
            let named = if model { named.next() } else { None };
            let using = ctx.usage.of(&target);
            // A change after the last look answers whether it was used today without reading it again.
            let changed = ctx.sizes.changed_after(&target).filter(|at| ctx.now - at < DAY);
            let need = if !using.active.is_empty() { Need::Any } else if changed.is_some() || model { Need::Recent } else { Need::Exact };
            let size = ctx.sizes.of(&target, need);
            if size.max < 200 * MIB && ctx.only.is_none() {
                continue;
            }
            let used = changed.unwrap_or(0).max(size.newest * 1000);
            let newest = (used > 0).then(|| iso(used));
            let mut judge = Judge::default();
            judge.used(&using);
            judge.mounts(&target);
            judge.doubt(newest.is_some() && ctx.now - used < DAY, || "used in the last 24 hours".into());
            judge.doubt(newest.is_none(), || "could not tell when it was last used".into());
            judge.doubt(model, || "large download that may be hard to get again".into());
            judge.doubt(size.unreadable > 0, || format!("{} entries could not be read", size.unreadable));
            if let Some(found) = &named {
                judge.references(found);
            }
            let (verdict, reasons) = judge.finish();
            items.push(Item {
                id,
                kind: source.kind,
                name: base(&target).to_string(),
                size: Size { min: size.min, max: size.max },
                what: describe(&source, &target),
                facts: facts! {
                    "idleDays": idle_days(newest.as_deref(), ctx.now),
                    "sizeAsOf": size.as_of.map(iso),
                    "watchedBy": (!using.passive.is_empty()).then(|| using.passive.join(", ")),
                },
                last_activity: newest.map(|at| Activity { at, source: "newest file".into() }),
                verdict,
                reasons,
                recovery: source.recovery.to_string(),
                loses: vec![],
                history: vec![],
                // What is in a cache changes all the time and is not lost. It must only be the same folder.
                fingerprint: hash(&(&target, std::fs::symlink_metadata(&target).map(|m| m.ino()).ok())),
                action: Action::RemovePath {
                    root: if source.each { source.root.clone() } else { parent(&source.root).to_string() },
                    path: target.clone(),
                },
                path: Some(target),
            });
        }
    }
    Ok(items)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_model_is_searched_by_the_name_scripts_use() {
        assert_eq!(model_name("/hub/models--org--name--v2"), "org/name--v2");
        assert!(is_model("/hub/datasets--a--b") && !is_model("/hub/version.txt"));
    }
}
