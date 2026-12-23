use serde::Serialize;
use std::ffi::{CStr, CString, c_void};
use std::fs;
use std::path::Path;
use std::sync::LazyLock;
use std::time::{SystemTime, UNIX_EPOCH};
use unicode_normalization::{UnicodeNormalization, is_nfc};

pub type Result<T> = std::result::Result<T, String>;

pub const DAY: i64 = 86_400_000;
pub const MIB: i64 = 1 << 20;

pub static HOME: LazyLock<String> = LazyLock::new(|| std::env::var("HOME").expect("HOME is not set"));

pub fn home(rest: &str) -> String {
    format!("{}/{rest}", *HOME)
}

pub fn expand(p: &str) -> String {
    match p.strip_prefix('~') {
        Some(rest) if rest.is_empty() || rest.starts_with('/') => format!("{}{rest}", *HOME),
        _ => p.to_string(),
    }
}

pub fn tilde(p: &str) -> String {
    if is_inside(p, &HOME) { format!("~{}", &p[HOME.len()..]) } else { p.to_string() }
}

pub fn is_inside(child: &str, parent: &str) -> bool {
    let parent = parent.strip_suffix('/').unwrap_or(parent);
    child.strip_prefix(parent).is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

/// One spelling for a path: tools disagree on how to store accented and Korean letters.
pub fn same(p: String) -> String {
    if p.is_ascii() || is_nfc(&p) { p } else { p.nfc().collect() }
}

pub fn base(p: &str) -> &str {
    p.trim_end_matches('/').rsplit('/').next().unwrap_or(p)
}

pub fn parent(p: &str) -> &str {
    match p.rfind('/') {
        Some(0) => "/",
        Some(at) => &p[..at],
        None => ".",
    }
}

pub fn exists(p: &str) -> bool {
    fs::symlink_metadata(p).is_ok()
}

pub fn is_dir(p: &str) -> bool {
    fs::symlink_metadata(p).is_ok_and(|m| m.is_dir())
}

/// Full paths of the entries of a folder, sorted. Empty when it cannot be read.
pub fn children(dir: &str) -> Vec<String> {
    let mut found: Vec<String> = fs::read_dir(dir)
        .map(|entries| entries.flatten().filter_map(|e| e.path().into_os_string().into_string().ok()).collect())
        .unwrap_or_default();
    found.sort_unstable();
    found
}

pub fn real(p: &str) -> Option<String> {
    fs::canonicalize(p).ok()?.into_os_string().into_string().ok()
}

/// Twelve hex digits of the SHA-256 of the parts as JSON.
pub fn hash(parts: &impl Serialize) -> String {
    unsafe extern "C" {
        fn CC_SHA256(data: *const c_void, len: u32, md: *mut u8) -> *mut u8;
    }
    let text = serde_json::to_vec(parts).expect("plain data");
    let mut digest = [0u8; 32];
    unsafe { CC_SHA256(text.as_ptr().cast(), text.len() as u32, digest.as_mut_ptr()) };
    digest[..6].iter().map(|b| format!("{b:02x}")).collect()
}

pub fn now() -> i64 {
    millis(SystemTime::now())
}

pub fn millis(t: SystemTime) -> i64 {
    match t.duration_since(UNIX_EPOCH) {
        Ok(d) => d.as_millis() as i64,
        Err(e) => -(e.duration().as_millis() as i64),
    }
}

pub fn iso(ms: i64) -> String {
    let (days, rest) = (ms.div_euclid(DAY), ms.rem_euclid(DAY));
    // Howard Hinnant's civil_from_days.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let (day, month) = (doy - (153 * mp + 2) / 5 + 1, if mp < 10 { mp + 3 } else { mp - 9 });
    let year = yoe + era * 400 + i64::from(month <= 2);
    let (h, m, s) = (rest / 3_600_000, rest / 60_000 % 60, rest / 1000 % 60);
    format!("{year:04}-{month:02}-{day:02}T{h:02}:{m:02}:{s:02}.{:03}Z", rest % 1000)
}

/// Milliseconds of an ISO 8601 time with a zone.
pub fn parse_iso(text: &str) -> Option<i64> {
    let number = |a: usize, b: usize| text.get(a..b)?.parse::<i64>().ok();
    let (y, mo, d) = (number(0, 4)?, number(5, 7)?, number(8, 10)?);
    let (h, mi, s) = (number(11, 13)?, number(14, 16)?, number(17, 19)?);
    if !(1..=12).contains(&mo) || !(1..=31).contains(&d) {
        return None;
    }
    let mut rest = text.get(19..)?;
    let mut ms = 0;
    if let Some(fraction) = rest.strip_prefix('.') {
        let digits = fraction.bytes().take_while(u8::is_ascii_digit).count();
        ms = format!("{:0<3}", &fraction[..digits.min(3)]).parse().ok()?;
        rest = &fraction[digits..];
    }
    let zone = match rest.as_bytes() {
        [b'Z'] => 0,
        [sign @ (b'+' | b'-'), ..] => {
            let digits: String = rest[1..].chars().filter(char::is_ascii_digit).collect();
            let minutes = digits.get(..2)?.parse::<i64>().ok()? * 60 + digits.get(2..4).unwrap_or("0").parse::<i64>().ok()?;
            if *sign == b'-' { -minutes } else { minutes }
        }
        _ => return None,
    };
    let year = if mo <= 2 { y - 1 } else { y };
    let era = year.div_euclid(400);
    let yoe = year.rem_euclid(400);
    let doy = (153 * (if mo > 2 { mo - 3 } else { mo + 9 }) + 2) / 5 + d - 1;
    let days = era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468;
    Some(days * DAY + ((h * 60 + mi - zone) * 60 + s) * 1000 + ms)
}

pub fn idle_days(at: Option<&str>, now: i64) -> Option<i64> {
    at.and_then(parse_iso).map(|t| ((now - t) / DAY).max(0))
}

pub fn gib(bytes: i64) -> String {
    let g = bytes as f64 / (1u64 << 30) as f64;
    if g >= 10.0 {
        format!("{g:.0}G")
    } else if g >= 0.95 {
        format!("{g:.1}G")
    } else {
        format!("{:.0}M", bytes as f64 / MIB as f64)
    }
}

/// Free and total bytes of the volume that holds the home folder.
pub fn disk_space() -> Result<(i64, i64)> {
    let path = CString::new(HOME.as_str()).map_err(|e| e.to_string())?;
    let mut s: libc::statfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statfs(path.as_ptr(), &mut s) } != 0 {
        return Err(format!("cannot read free space: {}", std::io::Error::last_os_error()));
    }
    let block = i64::from(s.f_bsize);
    Ok((s.f_bavail as i64 * block, s.f_blocks as i64 * block))
}

/// Where another disk is mounted in this folder, if one is. `folder` must be a real path.
pub fn mounted_inside(folder: &str) -> Result<Option<String>> {
    let count = unsafe { libc::getfsstat(std::ptr::null_mut(), 0, libc::MNT_NOWAIT) }.max(0) as usize + 8;
    let mut mounts: Vec<libc::statfs> = Vec::with_capacity(count);
    let size = (count * std::mem::size_of::<libc::statfs>()) as i32;
    let found = unsafe { libc::getfsstat(mounts.as_mut_ptr(), size, libc::MNT_NOWAIT) };
    if found <= 0 {
        return Err("cannot tell which disks are mounted".into());
    }
    unsafe { mounts.set_len(found as usize) };
    let mut places = mounts.iter().map(|m| unsafe { CStr::from_ptr(m.f_mntonname.as_ptr()) }.to_string_lossy().into_owned());
    Ok(places.find(|at| is_inside(at, folder)))
}

/// A private file, replaced in one step so a crash never leaves half of it.
pub fn write_private(file: &str, data: &[u8]) -> Result<()> {
    use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
    let fail = |e: std::io::Error| format!("{file}: {e}");
    fs::DirBuilder::new().recursive(true).mode(0o700).create(parent(file)).map_err(fail)?;
    let temporary = format!("{file}.{}", std::process::id());
    let mut out = fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&temporary).map_err(fail)?;
    std::io::Write::write_all(&mut out, data).map_err(fail)?;
    fs::rename(&temporary, file).map_err(fail)
}

pub fn read_json<T: serde::de::DeserializeOwned>(file: &str) -> Result<T> {
    let text = fs::read(Path::new(file)).map_err(|e| format!("{file}: {e}"))?;
    serde_json::from_slice(&text).map_err(|e| format!("{file}: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_survive_a_round_trip() {
        for text in ["1970-01-01T00:00:00.000Z", "2024-02-29T23:59:59.999Z", "2026-12-23T09:56:16.120Z", "1999-12-31T00:00:00.000Z"] {
            assert_eq!(iso(parse_iso(text).unwrap()), text);
        }
        assert_eq!(parse_iso("2026-12-23T09:00:00+09:00"), parse_iso("2026-12-23T00:00:00Z"));
        assert_eq!(parse_iso("2026-12-23T00:00:00.5Z"), parse_iso("2026-12-23T00:00:00.500Z"));
        assert_eq!(parse_iso("yesterday"), None);
    }

    #[test]
    fn a_folder_is_not_inside_a_longer_sibling() {
        assert!(is_inside("/w/app", "/w/app") && is_inside("/w/app/x", "/w/app/"));
        assert!(!is_inside("/w/app-two", "/w/app"));
    }

    #[test]
    fn hashes_match_the_first_version() {
        assert_eq!(hash(&("a",)), "0eb5b8d6f81b");
    }
}
