use super::{Context, Judge, first, item_id};
use crate::facts;
use crate::measure::Measurement;
use crate::process::cmd;
use crate::say;
use crate::text::Text;
use crate::types::{Action, Activity, Item, Kind, Size};
use crate::usage::references;
use crate::util::{MIB, Result, base, children, exists, hash, home, idle_days, iso, millis, parent};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::os::unix::fs::MetadataExt;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Device {
    udid: String,
    name: String,
    state: String,
    #[serde(default)]
    is_available: bool,
    data_path: String,
    #[serde(default)]
    data_path_size: i64,
    last_used_at: Option<String>,
    last_booted_at: Option<String>,
}

#[derive(Deserialize)]
struct Devices {
    devices: BTreeMap<String, Vec<Device>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Runtime {
    identifier: String,
    runtime_identifier: String,
    build: String,
    #[serde(default)]
    version: String,
    #[serde(default)]
    size_bytes: i64,
    #[serde(default)]
    deletable: bool,
    last_used_at: Option<String>,
    #[serde(default)]
    state: String,
}

impl Device {
    fn last_used(&self) -> Option<&String> {
        self.last_used_at.as_ref().max(self.last_booted_at.as_ref())
    }
}

fn seen(days: Option<i64>) -> Text {
    match days {
        None => say!("no record of use"),
        Some(0) => say!("used today"),
        Some(days) => say!("last used {} day(s) ago", days),
    }
}

/// None when this Mac has no simulators to report.
fn simctl<T: serde::de::DeserializeOwned>(args: &[&str]) -> Result<Option<T>> {
    let (ended, text) = cmd("/usr/bin/xcrun", &["simctl"]).args(args).minutes(2).output();
    if ended.code == Some(0) {
        return serde_json::from_str(&text).map(Some).map_err(|e| format!("simctl {} gave an unknown answer: {e}", args[0]));
    }
    if ended.stderr.contains("unable to find utility") || ended.stderr.contains("no developer tools") {
        return Ok(None);
    }
    Err(format!("simctl {} failed: {}", args[0], ended.stderr.trim().lines().next().unwrap_or("no reason given")))
}

/// Simulators and their runtimes. Both need the list of simulators, which is slow to get.
pub fn simulators(ctx: &mut Context, kinds: &[Kind]) -> Result<Vec<Item>> {
    // Starting simctl also starts a service that stays in memory, so leave it alone without Xcode's folders.
    if !exists("/Library/Developer/CoreSimulator") && !exists(&home("Library/Developer/CoreSimulator/Devices")) {
        return Ok(vec![]);
    }
    let Some(listed) = simctl::<Devices>(&["list", "devices", "-j"])? else { return Ok(vec![]) };
    let mut items = Vec::new();
    if kinds.contains(&Kind::Runtime) {
        match runtimes(ctx, &listed.devices) {
            Ok(found) => items.extend(found),
            Err(e) => ctx.warn(format!("simulator runtimes could not be checked: {e}")),
        }
    }
    if kinds.contains(&Kind::Simulator) {
        items.extend(devices(ctx, listed.devices));
    }
    Ok(items)
}

fn devices(ctx: &mut Context, listed: BTreeMap<String, Vec<Device>>) -> Vec<Item> {
    let all = ctx.only.is_some();
    let mut wanted: Vec<(String, String, Device)> = Vec::new();
    for (runtime, devices) in listed {
        let os = runtime.rsplit('.').next().unwrap_or("").replacen('-', " ", 1).replace('-', ".");
        for device in devices {
            let id = item_id(Kind::Simulator, &device.udid);
            let big = device.data_path_size >= 200 * MIB || all;
            if big && ctx.wants(&id) && !ctx.config.protects(parent(&device.data_path)) {
                wanted.push((id, os.clone(), device));
            }
        }
    }
    let names: Vec<_> = wanted.iter().map(|(_, _, d)| vec![d.udid.clone(), d.name.clone()]).collect();
    let named = references(ctx.config, &names);
    let mut items = Vec::new();
    for ((id, os, device), named) in wanted.into_iter().zip(named) {
        let folder = parent(&device.data_path).to_string();
        let at = device.last_used().cloned();
        let idle = idle_days(at.as_deref(), ctx.now);
        let mut judge = Judge::default();
        judge.block(device.state != "Shutdown", || say!("it is {}", device.state.to_lowercase()));
        judge.used(&ctx.usage.of(&folder));
        judge.tests(&ctx.usage.busy);
        judge.doubt(idle.is_none_or(|days| days < ctx.config.idle_days.device), || seen(idle));
        judge.references(&named);
        let size = if exists(&folder) {
            ctx.sizes.of(&folder, judge.need())
        } else {
            Measurement { min: Some(device.data_path_size), max: device.data_path_size, ..Default::default() }
        };
        let (verdict, reasons) = judge.finish();
        items.push(Item {
            id,
            kind: Kind::Simulator,
            group: "simulator".into(),
            path: Some(folder),
            size: Size { min: size.min, max: size.max },
            what: if device.is_available { say!("iOS Simulator device ({})", os) } else { say!("iOS Simulator device ({}), its runtime is gone", os) },
            verdict,
            reasons,
            recovery: say!("Create a new simulator with the same model."),
            loses: vec!["apps installed in it, their data and logins".into()],
            history: vec![],
            facts: facts! { "udid": device.udid, "state": device.state, "runtime": os, "available": device.is_available, "sizeAsOf": size.as_of.map(iso) },
            fingerprint: hash(&(&device.udid, &device.state, &at)),
            last_activity: at.map(|at| Activity { at, source: "simctl".into() }),
            name: device.name,
            action: Action::Simulator { udid: device.udid },
        });
    }
    items
}

fn runtimes(ctx: &Context, devices: &BTreeMap<String, Vec<Device>>) -> Result<Vec<Item>> {
    let Some(listed) = simctl::<BTreeMap<String, Runtime>>(&["runtime", "list", "-j"])? else { return Ok(vec![]) };
    let listed: Vec<(String, Runtime)> = listed
        .into_values()
        .map(|r| (item_id(Kind::Runtime, &r.identifier), r))
        .filter(|(id, r)| r.deletable && ctx.wants(id))
        .collect();
    if listed.is_empty() {
        return Ok(vec![]);
    }
    let (matched, chosen) = cmd("/usr/bin/xcrun", &["simctl", "runtime", "match", "list", "-j"]).output();
    let running: Vec<String> = devices.values().flatten().filter(|d| d.state != "Shutdown").map(|d| d.name.clone()).collect();
    let mut items = Vec::new();
    for (id, runtime) in listed {
        let used: Vec<&Device> = devices.get(&runtime.runtime_identifier).into_iter().flatten().filter(|d| d.last_used().is_some()).collect();
        let names: Vec<String> = used.iter().map(|d| d.name.clone()).collect();
        let idle = idle_days(runtime.last_used_at.as_deref(), ctx.now);
        let mut judge = Judge::default();
        // simctl may shut down booted simulators while it deletes a runtime, whichever one they use.
        judge.block(!running.is_empty(), || say!("simulators are running: {}", running.join(", ")));
        judge.tests(&ctx.usage.busy);
        judge.doubt(matched.code != Some(0), || say!("could not tell which runtime the installed Xcode uses"));
        judge.doubt(chosen.contains(&runtime.build), || say!("the installed Xcode uses it"));
        judge.doubt(idle.is_some_and(|days| days < ctx.config.idle_days.runtime), || seen(idle));
        judge.doubt(!used.is_empty(), || say!("used by {} simulator(s): {}", used.len(), first(&names, 3)));
        let (verdict, reasons) = judge.finish();
        items.push(Item {
            id,
            kind: Kind::Runtime,
            group: "runtime".into(),
            name: format!("{} ({})", runtime.version, runtime.build),
            path: None,
            size: Size { min: Some(runtime.size_bytes), max: runtime.size_bytes },
            what: say!("Simulator runtime {}", base(&runtime.runtime_identifier.replace('.', "/"))),
            last_activity: runtime.last_used_at.map(|at| Activity { at, source: "simctl".into() }),
            verdict,
            reasons,
            recovery: say!("Download it again in Xcode Settings > Components. Beta builds may no longer be offered."),
            loses: vec![],
            history: vec![],
            facts: facts! { "build": runtime.build, "state": runtime.state },
            fingerprint: hash(&(&runtime.identifier, used.iter().map(|d| &d.udid).collect::<Vec<_>>())),
            action: Action::Runtime { id: runtime.identifier },
        });
    }
    Ok(items)
}

pub fn emulators(ctx: &mut Context) -> Result<Vec<Item>> {
    let root = home(".android/avd");
    let wanted: Vec<(String, String)> = children(&root)
        .into_iter()
        .filter(|f| f.ends_with(".avd"))
        .map(|f| (item_id(Kind::Emulator, &f), f))
        .filter(|(id, f)| ctx.wants(id) && !ctx.config.protects(f))
        .collect();
    let name = |folder: &str| base(folder).trim_end_matches(".avd").to_string();
    let names: Vec<_> = wanted.iter().map(|(_, folder)| vec![name(folder)]).collect();
    let named = references(ctx.config, &names);
    let mut items = Vec::new();
    for ((id, folder), named) in wanted.into_iter().zip(named) {
        let name = name(&folder);
        let changed = |f: &String| std::fs::symlink_metadata(f).and_then(|m| m.modified()).map(millis).ok();
        let at = children(&folder).iter().filter_map(changed).max().map(iso);
        let idle = idle_days(at.as_deref(), ctx.now);
        let mut judge = Judge::default();
        judge.used(&ctx.usage.of(&folder));
        judge.mounts(&folder);
        judge.tests(&ctx.usage.busy);
        judge.doubt(idle.is_none_or(|days| days < ctx.config.idle_days.device), || seen(idle));
        judge.references(&named);
        let size = ctx.sizes.of(&folder, judge.need());
        let (verdict, reasons) = judge.finish();
        items.push(Item {
            id,
            kind: Kind::Emulator,
            group: "emulator".into(),
            size: Size { min: size.min, max: size.max },
            what: say!("Android emulator"),
            verdict,
            reasons,
            recovery: say!("Create a new emulator in Android Studio."),
            loses: vec!["apps installed in it, their data and logins".into()],
            history: vec![],
            facts: facts! { "idleDays": idle, "sizeAsOf": size.as_of.map(iso) },
            fingerprint: hash(&(&folder, &at, std::fs::symlink_metadata(&folder).map(|m| m.ino()).ok())),
            last_activity: at.map(|at| Activity { at, source: "newest file".into() }),
            action: Action::Emulator { ini: format!("{root}/{name}.ini"), path: folder.clone() },
            name,
            path: Some(folder),
        });
    }
    Ok(items)
}
