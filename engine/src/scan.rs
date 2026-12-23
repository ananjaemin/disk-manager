use crate::collect::{Context, caches::caches, devices::emulators, devices::simulators, worktrees::worktrees};
use crate::config::Config;
use crate::history::History;
use crate::sizes::Sizes;
use crate::types::{Item, Kind, Plan};
use crate::usage::Usage;
use crate::util::{Result, disk_space, hash, iso, now};
use std::ffi::CStr;

pub struct Work {
    pub items: usize,
    /// Folders whose size was remembered, and folders that had to be read.
    pub reused: usize,
    pub measured: usize,
}

/// A name for this Mac that says nothing about it.
pub fn machine() -> Result<String> {
    let mut id = [0u8; 16];
    let wait = libc::timespec { tv_sec: 5, tv_nsec: 0 };
    if unsafe { libc::gethostuuid(id.as_mut_ptr(), &wait) } != 0 {
        return Err("cannot identify this Mac".into());
    }
    let hex: String = id.iter().map(|b| format!("{b:02X}")).collect();
    Ok(hash(&(format!("{}-{}-{}-{}-{}", &hex[..8], &hex[8..12], &hex[12..16], &hex[16..20], &hex[20..]),)))
}

pub fn host() -> String {
    let mut name = [0u8; 256];
    unsafe { libc::gethostname(name.as_mut_ptr().cast(), name.len() - 1) };
    let name = CStr::from_bytes_until_nul(&name).map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    name.trim_end_matches(".local").to_string()
}

pub fn chip() -> String {
    let mut name = [0u8; 128];
    let mut size = name.len();
    unsafe { libc::sysctlbyname(c"machdep.cpu.brand_string".as_ptr(), name.as_mut_ptr().cast(), &mut size, std::ptr::null_mut(), 0) };
    let name = CStr::from_bytes_until_nul(&name).map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    short_chip(&name)
}

/// Intel's names are long, and differ in ways that do not help to tell two Macs apart.
fn short_chip(name: &str) -> String {
    if name.starts_with("Intel") { "Intel Mac".into() } else { name.trim_start_matches("Apple ").to_string() }
}

/// Processor seconds of this program and of the ones it ran, and its peak memory in bytes.
fn spent() -> (f64, f64, i64) {
    let ask = |who| {
        let mut u: libc::rusage = unsafe { std::mem::zeroed() };
        unsafe { libc::getrusage(who, &mut u) };
        let seconds = |t: libc::timeval| t.tv_sec as f64 + t.tv_usec as f64 / 1e6;
        (seconds(u.ru_utime) + seconds(u.ru_stime), u.ru_maxrss)
    };
    let own = ask(libc::RUSAGE_SELF);
    (own.0, ask(libc::RUSAGE_CHILDREN).0, own.1)
}

fn collect(ctx: &mut Context, kinds: &[Kind], progress: &mut dyn FnMut(&str)) -> Vec<Item> {
    type Collect = fn(&mut Context, &[Kind]) -> Result<Vec<Item>>;
    let steps: [(&str, &[Kind], Collect); 4] = [
        ("caches", &[Kind::Cache, Kind::Model], |ctx, _| caches(ctx)),
        ("simulators", &[Kind::Simulator, Kind::Runtime], simulators),
        ("emulators", &[Kind::Emulator], |ctx, _| emulators(ctx)),
        ("worktrees", &[Kind::Worktree], |ctx, _| worktrees(ctx)),
    ];
    let mut items = Vec::new();
    for (name, own, step) in steps {
        if !own.iter().any(|k| kinds.contains(k)) {
            continue;
        }
        let before = spent();
        let result = step(ctx, kinds);
        let after = spent();
        progress(&format!("{name}: cpu {:.1}s here, {:.1}s in other programs, peak {} MB", after.0 - before.0, after.1 - before.1, after.2 >> 20));
        match result {
            Ok(found) => items.extend(found.into_iter().filter(|i| kinds.contains(&i.kind))),
            Err(e) => ctx.warn(format!("{name} could not be checked: {e}")),
        }
    }
    items
}

pub fn scan(config: &Config, kinds: &[Kind], sizes: Sizes, progress: &mut dyn FnMut(&str)) -> Result<(Plan, Work)> {
    let mut warnings = Vec::new();
    let history = if kinds.contains(&Kind::Worktree) { History::read(&mut |w| warnings.push(w)) } else { History::default() };
    let mut ctx = Context { config, usage: Usage::read(config)?, history, now: now(), sizes, warnings, only: None };
    let (own, others, peak) = spent();
    progress(&format!("start: cpu {own:.1}s here, {others:.1}s in other programs, peak {} MB", peak >> 20));
    let mut items = collect(&mut ctx, kinds, progress);
    items.sort_by_key(|i| std::cmp::Reverse(i.size.min.unwrap_or(i.size.max)));
    let Context { sizes, mut warnings, .. } = ctx;
    let (reused, measured) = match &sizes {
        Sizes::Remembered { saved, .. } => (saved.reused, saved.measured),
        _ => (0, items.len()),
    };
    if let Err(e) = sizes.save() {
        warnings.push(format!("sizes could not be remembered: {e}"));
    }
    let at = iso(now());
    let (free, total) = disk_space()?;
    let work = Work { items: items.len(), reused, measured };
    let id = at[..19].replace(['-', ':'], "").replace('T', "-");
    Ok((Plan { id, host: host(), chip: chip(), machine: machine()?, created_at: at, free, total, items, warnings }, work))
}

/// Looks at one item again with fresh process and file information.
pub fn recheck(config: &Config, item: &Item) -> Result<(Option<Item>, Vec<String>)> {
    let mut warnings = Vec::new();
    let history = if item.kind == Kind::Worktree { History::read(&mut |w| warnings.push(w)) } else { History::default() };
    // A cache shows it is in use by its newest file, so it is measured again. Other kinds have better signs.
    let sizes = if matches!(item.kind, Kind::Cache | Kind::Model) { Sizes::Fresh { threads: 2 } } else { Sizes::Skipped };
    let mut ctx = Context { config, usage: Usage::read(config)?, history, now: now(), sizes, warnings, only: Some(item.id.clone()) };
    let found = collect(&mut ctx, &[item.kind], &mut |_| ()).into_iter().find(|i| i.id == item.id);
    Ok((found, ctx.warnings))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mac_is_called_by_a_short_name() {
        assert_eq!(short_chip("Apple M1 Max"), "M1 Max");
        assert_eq!(short_chip("Intel(R) Core(TM) i7-9750H CPU @ 2.60GHz"), "Intel Mac");
    }
}
