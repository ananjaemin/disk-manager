//! Which programs work in a folder, and which files name it.

use crate::config::Config;
use crate::containers::Containers;
use crate::process::cmd;
use crate::util::{Result, base, children, home, is_inside, real, same};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::ffi::{CStr, c_int, c_void};
use std::fs::File;
use std::io::Read;

/// Programs that keep folders open just to watch or index them.
const PASSIVE: [&str; 8] = ["watchman", "fseventsd", "mds", "mds_stores", "mdworker", "mdworker_shared", "Finder", "QuickLookUIService"];

/// Shells only carry another program's name in their arguments.
const SHELL: [&str; 7] = ["sh", "bash", "zsh", "fish", "ssh", "grep", "pgrep"];

#[derive(Debug, Default)]
pub struct Use {
    /// Programs working in the folder. Any of these blocks a delete.
    pub active: Vec<String>,
    /// Watchers and indexers, which do not.
    pub passive: Vec<String>,
    /// What could not say whether a container works in it.
    pub unknown: Vec<String>,
}

#[derive(Debug, Default, Clone, PartialEq)]
pub struct References {
    pub files: Vec<String>,
    /// False when some folder could not be searched.
    pub complete: bool,
}

struct Process {
    pid: i32,
    parent: i32,
    command: String,
}

/// What is running now. An empty one means nothing is.
#[derive(Default)]
pub struct Usage {
    /// Every open, mapped or working path with its processes.
    open: BTreeMap<String, Vec<i32>>,
    names: HashMap<i32, String>,
    processes: Vec<Process>,
    own: HashSet<i32>,
    pub containers: Containers,
    /// Automated tests running now, by command.
    pub busy: Vec<String>,
}

impl Usage {
    pub fn read(config: &Config) -> Result<Usage> {
        let mut processes = Vec::new();
        let ended = cmd("/bin/ps", &["-axww", "-o", "pid=,ppid=,command="]).split(b'\n', |line| processes.extend(parse_process(line)));
        let mut open: BTreeMap<String, Vec<i32>> = BTreeMap::new();
        let mut names = HashMap::new();
        let regions = region_flavor();
        for pid in all_processes() {
            let mut any = false;
            open_paths(pid, regions, |path| {
                any = true;
                // Most paths are libraries that many programs share.
                let users = match open.get_mut(path) {
                    Some(users) => users,
                    None => open.entry(same(path.to_string())).or_default(),
                };
                if users.last() != Some(&pid) {
                    users.push(pid);
                }
            });
            if any {
                names.insert(pid, process_name(pid));
            }
        }
        let me = std::process::id() as i32;
        // Prove that both answers are real by finding ourselves in them.
        if ended.code != Some(0) || !processes.iter().any(|p| p.pid == me) || !names.contains_key(&me) {
            return Err(format!("cannot tell which files are in use (ps: {:?})", ended.code));
        }
        let own = own_family(&processes, me);
        let busy = processes
            .iter()
            .filter(|p| !own.contains(&p.pid) && !SHELL.contains(&program(&p.command).trim_start_matches('-')))
            .filter(|p| config.busy_commands.iter().any(|needle| p.command.contains(needle)))
            .map(|p| format!("{} ({})", program(&p.command), p.pid))
            .collect();
        Ok(Usage { open, names, processes, own, containers: Containers::read(), busy })
    }

    /// For tests: one program working in one folder.
    pub fn only(path: &str, name: &str) -> Usage {
        Usage { open: BTreeMap::from([(path.to_string(), vec![1])]), names: HashMap::from([(1, name.to_string())]), ..Usage::default() }
    }

    pub fn of(&self, folder: &str) -> Use {
        let mut found = (BTreeSet::new(), BTreeSet::new());
        let me = std::process::id() as i32;
        let mut add = |pid: i32, name: &str| {
            let set = if PASSIVE.contains(&name) { &mut found.1 } else { &mut found.0 };
            set.insert(format!("{name} ({pid})"));
        };
        // Open files are reported by real path, so a symlinked parent would hide every user.
        let target = same(real(folder).unwrap_or_else(|| folder.to_string()));
        let inside = format!("{target}/");
        let below = self.open.range(inside.clone()..).take_while(|(path, _)| path.starts_with(&inside));
        for pid in self.open.get(&target).into_iter().chain(below.map(|(_, users)| users)).flatten() {
            if *pid != me {
                add(*pid, self.names.get(pid).map_or("a program", String::as_str));
            }
        }
        let written = same(folder.to_string());
        for p in &self.processes {
            if !self.own.contains(&p.pid) && (mentions(&p.command, &target) || mentions(&p.command, &written)) {
                add(p.pid, program(&p.command));
            }
        }
        let inside = self.containers.mounts.iter().filter(|(path, _)| is_inside(path, &target));
        found.0.extend(inside.map(|(_, name)| format!("{name} (container)")));
        Use { active: found.0.into_iter().collect(), passive: found.1.into_iter().collect(), unknown: self.containers.failed.clone() }
    }
}

fn parse_process(line: &str) -> Option<Process> {
    let (pid, rest) = line.trim_start().split_once(' ')?;
    let (parent, command) = rest.trim_start().split_once(' ')?;
    Some(Process { pid: pid.parse().ok()?, parent: parent.parse().ok()?, command: same(command.to_string()) })
}

fn program(command: &str) -> &str {
    base(command.split(' ').next().unwrap_or(command))
}

/// This process and everything above it: the shell or agent that asked must not count as a user.
fn own_family(processes: &[Process], me: i32) -> HashSet<i32> {
    let parents: HashMap<i32, i32> = processes.iter().map(|p| (p.pid, p.parent)).collect();
    let mut own = HashSet::new();
    let mut pid = me;
    while pid > 1 && own.insert(pid) {
        pid = parents.get(&pid).copied().unwrap_or(0);
    }
    own
}

/// True when `text` names `token` itself, not a longer name that starts the same way.
pub fn mentions(text: &str, token: &str) -> bool {
    let longer = |b: u8| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-');
    let mut from = 0;
    while let Some(at) = text[from..].find(token) {
        let end = from + at + token.len();
        if text.as_bytes().get(end).is_none_or(|b| !longer(*b)) {
            return true;
        }
        from = end;
    }
    false
}

// Offsets and sizes from <sys/proc_info.h>. The kernel returns the size it filled in, which is checked.
const PROC_PIDLISTFDS: c_int = 1;
const PROC_PIDREGIONPATHINFO: c_int = 8;
/// The same answer, but skipping every region without a file: a few per program instead of thousands.
/// It is missing from the public header, so it is used only when it works.
const PROC_PIDREGIONPATHINFO2: c_int = 22;
const PROC_PIDVNODEPATHINFO: c_int = 9;
const PROC_PIDFDVNODEPATHINFO: c_int = 2;
const PROX_FDTYPE_VNODE: i32 = 1;
const VNODE_INFO: usize = 152;
const MAXPATHLEN: usize = 1024;
const FD_INFO: usize = 24 + VNODE_INFO + MAXPATHLEN;
const DIRS_INFO: usize = 2 * (VNODE_INFO + MAXPATHLEN);
const REGION: usize = 96;
const REGION_INFO: usize = REGION + VNODE_INFO + MAXPATHLEN;

/// The quick way to list mapped files when this macOS has it: it must find this program's own file.
fn region_flavor() -> c_int {
    let mut info = [0u8; REGION_INFO];
    let me = std::process::id() as i32;
    let filled = unsafe { libc::proc_pidinfo(me, PROC_PIDREGIONPATHINFO2, 0, info.as_mut_ptr().cast(), REGION_INFO as c_int) };
    let works = filled as usize == REGION_INFO && text(&info[REGION_INFO - MAXPATHLEN..]).is_some();
    if works { PROC_PIDREGIONPATHINFO2 } else { PROC_PIDREGIONPATHINFO }
}

fn all_processes() -> Vec<i32> {
    let mut pids = vec![0i32; 4096];
    loop {
        let count = unsafe { libc::proc_listallpids(pids.as_mut_ptr().cast(), (pids.len() * 4) as c_int) };
        if count < 0 {
            return vec![];
        }
        if (count as usize) < pids.len() {
            pids.truncate(count as usize);
            return pids;
        }
        pids.resize(pids.len() * 2, 0);
    }
}

fn process_name(pid: i32) -> String {
    let mut name = [0u8; 64];
    unsafe { libc::proc_name(pid, name.as_mut_ptr().cast::<c_void>(), name.len() as u32) };
    text(&name).unwrap_or("a program").to_string()
}

fn text(bytes: &[u8]) -> Option<&str> {
    CStr::from_bytes_until_nul(bytes).ok()?.to_str().ok().filter(|s| !s.is_empty())
}

/// System files are open everywhere and are never offered.
fn relevant(path: &str) -> bool {
    path.starts_with('/') && !["/System/", "/usr/lib/", "/usr/share/", "/dev/", "/private/var/db/"].iter().any(|p| path.starts_with(p))
}

/// Paths that `lsof` would list: open files, working folders and mapped files such as the program itself.
/// Like `lsof`, this sees nothing of processes that belong to another user unless it runs as root.
fn open_paths(pid: i32, regions: c_int, mut each: impl FnMut(&str)) {
    let mut found = |bytes: &[u8]| {
        if let Some(path) = text(bytes).filter(|p| relevant(p)) {
            each(path);
        }
    };
    let ask = |flavor: c_int, arg: u64, out: &mut [u8]| unsafe { libc::proc_pidinfo(pid, flavor, arg, out.as_mut_ptr().cast(), out.len() as c_int) };
    let mut info = [0u8; DIRS_INFO];
    if ask(PROC_PIDVNODEPATHINFO, 0, &mut info) as usize != DIRS_INFO {
        return;
    }
    found(&info[VNODE_INFO..VNODE_INFO + MAXPATHLEN]);
    found(&info[DIRS_INFO - MAXPATHLEN..]);

    let mut fds = vec![0u8; 8 * 256];
    loop {
        let filled = ask(PROC_PIDLISTFDS, 0, &mut fds);
        if filled <= 0 {
            break;
        }
        if filled as usize == fds.len() {
            fds.resize(fds.len() * 4, 0);
            continue;
        }
        for entry in fds[..filled as usize].chunks_exact(8) {
            let number = |at: usize| i32::from_ne_bytes(entry[at..at + 4].try_into().unwrap());
            if number(4) != PROX_FDTYPE_VNODE {
                continue;
            }
            let mut info = [0u8; FD_INFO];
            let filled = unsafe { libc::proc_pidfdinfo(pid, number(0), PROC_PIDFDVNODEPATHINFO, info.as_mut_ptr().cast(), FD_INFO as c_int) };
            if filled as usize == FD_INFO {
                found(&info[FD_INFO - MAXPATHLEN..]);
            }
        }
        break;
    }

    let mut address = 0u64;
    let mut info = [0u8; REGION_INFO];
    while ask(regions, address, &mut info) as usize == REGION_INFO {
        found(&info[REGION_INFO - MAXPATHLEN..]);
        let number = |at: usize| u64::from_ne_bytes(info[at..at + 8].try_into().unwrap());
        let next = number(REGION - 16).saturating_add(number(REGION - 8));
        if next <= address {
            break;
        }
        address = next;
    }
}

const TYPES: [&str; 10] = ["json", "yml", "yaml", "toml", "plist", "sh", "py", "js", "mjs", "ts"];
const SKIP: [&str; 6] = ["node_modules", "site-packages", ".venv", ".git", "runs", "sessions"];

/// Finds launch agents, settings and scripts that name any of the tokens of each group.
/// Every file is read once, however many groups there are.
pub fn references(config: &Config, groups: &[Vec<String>]) -> Vec<References> {
    let mut found = vec![References { files: vec![], complete: true }; groups.len()];
    if groups.is_empty() {
        return found;
    }
    let mine = home("Library/LaunchAgents");
    let mut complete = true;
    for folder in [mine.as_str(), "/Library/LaunchAgents", "/Library/LaunchDaemons"] {
        for file in children(folder) {
            match std::fs::read(&file) {
                Ok(bytes) => {
                    let text = String::from_utf8_lossy(&bytes);
                    for (group, result) in groups.iter().zip(&mut found) {
                        if group.iter().any(|token| mentions(&text, token)) {
                            result.files.push(file.clone());
                        }
                    }
                }
                // Some system-wide files are readable only by root.
                Err(_) => complete &= folder != mine,
            }
        }
    }
    let longest = groups.iter().flatten().map(String::len).max().unwrap_or(0);
    let mut search = Search { groups, longest, buffer: vec![0; 64 * 1024 + longest], found: &mut found };
    for root in &config.reference_roots {
        complete &= search.folder(root);
    }
    found.iter_mut().for_each(|r| r.complete = complete);
    found
}

struct Search<'a> {
    groups: &'a [Vec<String>],
    longest: usize,
    buffer: Vec<u8>,
    found: &'a mut [References],
}

impl Search<'_> {
    fn folder(&mut self, dir: &str) -> bool {
        let Ok(entries) = std::fs::read_dir(dir) else { return false };
        let mut complete = true;
        for entry in entries {
            let Ok(entry) = entry else { return false };
            let (Ok(kind), Ok(name)) = (entry.file_type(), entry.file_name().into_string()) else {
                complete = false;
                continue;
            };
            let path = format!("{dir}/{name}");
            if kind.is_dir() {
                complete &= SKIP.contains(&name.as_str()) || self.folder(&path);
            } else if kind.is_file() && name.rsplit_once('.').is_some_and(|(_, ext)| TYPES.contains(&ext)) {
                complete &= self.file(&path).is_ok();
            }
        }
        complete
    }

    /// Reads in pieces that overlap by the longest token, so a large file costs no memory.
    fn file(&mut self, path: &str) -> std::io::Result<()> {
        let mut file = File::open(path)?;
        let mut hit = vec![false; self.groups.len()];
        let mut kept = 0;
        let mut first = true;
        loop {
            let read = file.read(&mut self.buffer[kept..])?;
            if read == 0 {
                break;
            }
            let piece = &self.buffer[..kept + read];
            if std::mem::take(&mut first) && piece.contains(&0) {
                return Ok(()); // A binary file, such as a compiled property list.
            }
            for (group, hit) in self.groups.iter().zip(&mut hit) {
                *hit = *hit || group.iter().any(|t| contains(piece, t.as_bytes()));
            }
            let keep = self.longest.saturating_sub(1).min(piece.len());
            let from = piece.len() - keep;
            self.buffer.copy_within(from..from + keep, 0);
            kept = keep;
        }
        for (result, hit) in self.found.iter_mut().zip(hit) {
            if hit {
                result.files.push(path.to_string());
            }
        }
        Ok(())
    }
}

fn contains(text: &[u8], token: &[u8]) -> bool {
    unsafe { !libc::memmem(text.as_ptr().cast(), text.len(), token.as_ptr().cast(), token.len()).is_null() }
}
