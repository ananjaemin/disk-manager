//! Finds the agent threads and sessions that worked in a folder. Titles only: no conversation is read.

use crate::types::HistoryEntry;
use crate::util::{Result, children, exists, home, is_inside, iso, millis};
use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::io::Read;

pub struct Session {
    pub cwd: String,
    pub file: String,
    pub changed: i64,
}

#[derive(Default)]
pub struct History {
    pub threads: Vec<(String, HistoryEntry)>,
    pub codex: Vec<Session>,
    /// Where Claude Code keeps its sessions. Empty to skip them.
    pub claude: String,
    /// Sources that could not be read, so "no agent is running" is not proven.
    pub failed: Vec<String>,
}

impl History {
    pub fn read(warn: &mut dyn FnMut(String)) -> History {
        let mut history = History { claude: home(".claude/projects"), ..History::default() };
        let mut failed = |name: &str, error: String| {
            history.failed.push(name.to_string());
            warn(format!("{name} history could not be read: {error}"));
        };
        let threads = t3_threads(&home(".t3/userdata/statev2.sqlite")).map_err(|e| failed("T3 Code", e)).unwrap_or_default();
        let codex = codex_sessions(&home(".codex/sessions")).map_err(|e| failed("Codex", e)).unwrap_or_default();
        History { threads, codex, ..history }
    }

    pub fn of(&self, folder: &str) -> Vec<HistoryEntry> {
        let mut found: Vec<HistoryEntry> = self.threads.iter().filter(|(cwd, _)| is_inside(cwd, folder)).map(|(_, e)| e.clone()).collect();
        found.extend(claude_sessions(folder, &self.claude));
        found.extend(newest("Codex", self.codex.iter().filter(|s| is_inside(&s.cwd, folder)).map(|s| (s.file.as_str(), s.changed))));
        found.sort_by(|a, b| b.at.cmp(&a.at));
        found
    }
}

fn newest<'a>(source: &str, files: impl Iterator<Item = (&'a str, i64)>) -> Option<HistoryEntry> {
    let mut count = 0;
    let last = files.inspect(|_| count += 1).max_by_key(|(_, changed)| *changed)?;
    let title = if count == 1 { "1 session".to_string() } else { format!("{count} sessions") };
    Some(HistoryEntry { source: source.into(), title, at: Some(iso(last.1)), reference: last.0.into(), live: false, open: false })
}

/// Claude Code names each project folder after the working directory, with other characters as dashes.
pub fn claude_sessions(folder: &str, root: &str) -> Option<HistoryEntry> {
    if root.is_empty() {
        return None;
    }
    // It counts UTF-16 units, so a letter outside the basic plane becomes two dashes.
    let name: String = folder.encode_utf16().map(|u| char::from_u32(u.into()).filter(char::is_ascii_alphanumeric).unwrap_or('-')).collect();
    let files: Vec<(String, i64)> = children(&format!("{root}/{name}"))
        .into_iter()
        .filter(|f| f.ends_with(".jsonl"))
        .filter_map(|f| Some((millis(std::fs::metadata(&f).ok()?.modified().ok()?), f)).map(|(t, f)| (f, t)))
        .collect();
    newest("Claude Code", files.iter().map(|(f, t)| (f.as_str(), *t)))
}

/// The working folder is in the first line of each file.
fn codex_sessions(root: &str) -> Result<Vec<Session>> {
    fn visit(dir: &str, found: &mut Vec<Session>) -> std::io::Result<()> {
        for entry in std::fs::read_dir(dir)? {
            let entry = entry?;
            let Ok(path) = entry.path().into_os_string().into_string() else { continue };
            if entry.file_type()?.is_dir() {
                visit(&path, found)?;
            } else if path.ends_with(".jsonl") {
                let mut file = std::fs::File::open(&path)?;
                let mut head = [0u8; 2048];
                let mut filled = 0;
                while filled < head.len() {
                    match file.read(&mut head[filled..])? {
                        0 => break,
                        n => filled += n,
                    }
                }
                if let Some(cwd) = working_folder(&head[..filled]) {
                    found.push(Session { cwd, file: path, changed: millis(file.metadata()?.modified()?) });
                }
            }
        }
        Ok(())
    }
    let mut found = Vec::new();
    if exists(root) {
        visit(root, &mut found).map_err(|e| e.to_string())?;
    }
    Ok(found)
}

fn working_folder(head: &[u8]) -> Option<String> {
    let text = String::from_utf8_lossy(head);
    let value = &text[text.find("\"cwd\":\"")? + 6..];
    let mut escaped = false;
    let end = value.bytes().skip(1).position(|b| {
        let end = b == b'"' && !escaped;
        escaped = b == b'\\' && !escaped;
        end
    })?;
    serde_json::from_str(&value[..end + 2]).ok()
}

// A state that a later T3 Code adds counts as running.
const THREADS: &CStr = c"select t.thread_id, t.title, t.updated_at, json_extract(t.payload_json, '$.worktreePath'),
  t.archived_at is null and json_extract(t.payload_json, '$.settledAt') is null,
  exists (select 1 from orchestration_v2_projection_runs r where r.thread_id = t.thread_id
    and r.status not in ('completed', 'interrupted', 'failed', 'cancelled', 'rolled_back'))
from orchestration_v2_projection_threads t
where t.deleted_at is null and json_extract(t.payload_json, '$.worktreePath') is not null";

pub fn t3_threads(file: &str) -> Result<Vec<(String, HistoryEntry)>> {
    if !exists(file) {
        return Ok(vec![]);
    }
    let mut found = Vec::new();
    query(file, THREADS, |column| {
        let text = |i| column(i).unwrap_or_default();
        found.push((
            text(3),
            HistoryEntry { source: "T3 Code".into(), title: text(1), at: column(2), reference: text(0), open: text(4) == "1", live: text(5) == "1" },
        ));
    })?;
    Ok(found)
}

// The SQLite that comes with macOS.
#[link(name = "sqlite3")]
unsafe extern "C" {
    fn sqlite3_open_v2(file: *const c_char, db: *mut *mut c_void, flags: c_int, vfs: *const c_char) -> c_int;
    fn sqlite3_busy_timeout(db: *mut c_void, ms: c_int) -> c_int;
    fn sqlite3_prepare_v2(db: *mut c_void, sql: *const c_char, len: c_int, statement: *mut *mut c_void, tail: *mut *const c_char) -> c_int;
    fn sqlite3_step(statement: *mut c_void) -> c_int;
    fn sqlite3_column_text(statement: *mut c_void, column: c_int) -> *const c_char;
    fn sqlite3_finalize(statement: *mut c_void) -> c_int;
    fn sqlite3_errmsg(db: *mut c_void) -> *const c_char;
    fn sqlite3_close(db: *mut c_void) -> c_int;
}

fn query(file: &str, sql: &CStr, mut each: impl FnMut(&dyn Fn(c_int) -> Option<String>)) -> Result<()> {
    const READ_ONLY: c_int = 1;
    const ROW: c_int = 100;
    const DONE: c_int = 101;
    let path = CString::new(file).map_err(|e| e.to_string())?;
    let string = |p: *const c_char| if p.is_null() { None } else { Some(unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned()) };
    unsafe {
        let (mut db, mut statement) = (std::ptr::null_mut(), std::ptr::null_mut());
        let mut code = sqlite3_open_v2(path.as_ptr(), &mut db, READ_ONLY, std::ptr::null());
        if code == 0 {
            sqlite3_busy_timeout(db, 5000);
            code = sqlite3_prepare_v2(db, sql.as_ptr(), -1, &mut statement, std::ptr::null_mut());
        }
        if code == 0 {
            loop {
                code = sqlite3_step(statement);
                if code != ROW {
                    break;
                }
                each(&|column| string(sqlite3_column_text(statement, column)));
            }
        }
        let result = if code == DONE { Ok(()) } else { Err(string(sqlite3_errmsg(db)).unwrap_or_else(|| format!("SQLite error {code}"))) };
        sqlite3_finalize(statement);
        sqlite3_close(db);
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_working_folder_is_read_from_a_cut_off_line() {
        assert_eq!(working_folder(br#"{"cwd":"/w/\"a\" b\\","x":"#).as_deref(), Some("/w/\"a\" b\\"));
        assert_eq!(working_folder(br#"{"cwd":"/w/cut"#), None);
    }
}
