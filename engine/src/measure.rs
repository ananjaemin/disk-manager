//! How much a delete frees.
//!
//! APFS files can share blocks (clones), so `du` overstates it.
//!   min  blocks no other file shares: at least this much is freed
//!   max  every block, like `du`: at most this much is freed
//! Files cloned only from each other inside one folder count as shared, so the truth lies between.
//!
//! `getattrlistbulk` returns a whole buffer of entries with their sizes in one call, where reading
//! a folder and then asking about each file takes two calls or more per file.

use std::collections::HashMap;
use std::ffi::{CString, c_int, c_void};
use std::hash::{BuildHasherDefault, Hasher};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::MetadataExt;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::{Condvar, Mutex};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Measurement {
    pub min: Option<i64>,
    pub max: i64,
    /// Newest change of any file, in seconds since 1970. Zero when unknown.
    pub newest: i64,
    pub unreadable: u32,
    /// When it was measured, in milliseconds, if the folder has changed since.
    pub as_of: Option<i64>,
}

const BUFFER: usize = 64 * 1024;

const ATTR_CMN_RETURNED_ATTRS: u32 = 0x8000_0000;
const ATTR_CMN_ERROR: u32 = 0x2000_0000;
const ATTR_CMN_NAME: u32 = 0x1;
const ATTR_CMN_OBJTYPE: u32 = 0x8;
const ATTR_CMN_MODTIME: u32 = 0x400;
const ATTR_CMN_FILEID: u32 = 0x0200_0000;
const ATTR_FILE_LINKCOUNT: u32 = 0x1;
const ATTR_FILE_ALLOCSIZE: u32 = 0x4;
const ATTR_CMNEXT_PRIVATESIZE: u32 = 0x8;
/// Always reserve room for every attribute, so each entry has the layout below.
const FSOPT_PACK_INVAL_ATTRS: u64 = 0x8;
const FSOPT_ATTR_CMN_EXTENDED: u64 = 0x20;
const VREG: u32 = 1;
const VDIR: u32 = 2;

// length, returned attributes (5 words), error, name reference, type, time, inode, links, size, private
const RETURNED_FORK: usize = 20;
const ERROR: usize = 24;
const NAME: usize = 28;
const TYPE: usize = 36;
const TIME: usize = 40;
const INODE: usize = 56;
const LINKS: usize = 64;
const SIZE: usize = 68;
const PRIVATE: usize = 76;
const FILE_ENTRY: usize = 84;
/// A folder has no link count or size, so its entry ends earlier.
const DIR_ENTRY: usize = 64;

#[repr(C)]
struct AttrList {
    count: u16,
    reserved: u16,
    common: u32,
    volume: u32,
    dir: u32,
    file: u32,
    fork: u32,
}

unsafe extern "C" {
    fn getattrlistbulk(fd: c_int, want: *const AttrList, buffer: *mut c_void, size: usize, options: u64) -> c_int;
}

#[derive(Default)]
struct InodeHasher(u64);

impl Hasher for InodeHasher {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, _: &[u8]) {
        unreachable!("only inode numbers are hashed")
    }
    fn write_u64(&mut self, n: u64) {
        self.0 = n.wrapping_mul(11_400_714_819_323_198_485).rotate_right(20);
    }
}

/// Names still to be found, and private 4K blocks, of a file with several hard links.
type Links = HashMap<u64, (u32, u32), BuildHasherDefault<InodeHasher>>;

struct Queue {
    dirs: Vec<Vec<u8>>,
    active: usize,
}

struct Walk {
    device: i32,
    queue: Mutex<Queue>,
    ready: Condvar,
    idle: AtomicUsize,
    links: Mutex<Links>,
}

#[derive(Default)]
struct Totals {
    private: i64,
    allocated: i64,
    newest: i64,
    unreadable: u32,
}

/// Uses up to `threads` threads. One is enough when nobody is waiting.
pub fn measure(target: &str, threads: usize) -> Measurement {
    let Ok(root) = std::fs::symlink_metadata(target) else {
        return Measurement { min: Some(0), unreadable: 1, ..Default::default() };
    };
    let own = root.blocks() as i64 * 512;
    let mut all = Totals { private: own, allocated: own, newest: root.mtime(), unreadable: 0 };
    if root.is_dir() {
        let threads = threads.max(1);
        let walk = Walk {
            device: root.dev() as i32,
            queue: Mutex::new(Queue { dirs: vec![std::ffi::OsStr::new(target).as_bytes().to_vec()], active: threads }),
            ready: Condvar::new(),
            idle: AtomicUsize::new(0),
            links: Mutex::default(),
        };
        let mut add = |t: Totals| {
            all.private += t.private;
            all.allocated += t.allocated;
            all.newest = all.newest.max(t.newest);
            all.unreadable += t.unreadable;
        };
        if threads == 1 {
            add(walk.work());
        } else {
            std::thread::scope(|s| {
                let start = || std::thread::Builder::new().stack_size(128 * 1024).spawn_scoped(s, || walk.work());
                let helpers: Vec<_> = (0..threads).map(|_| start().expect("a thread")).collect();
                helpers.into_iter().for_each(|h| add(h.join().expect("the walk does not panic")));
            });
        }
    }
    Measurement { min: Some(all.private), max: all.allocated, newest: all.newest, unreadable: all.unreadable, as_of: None }
}

impl Walk {
    fn work(&self) -> Totals {
        let mut totals = Totals::default();
        let mut buffer = vec![0u8; BUFFER];
        let mut own: Vec<Vec<u8>> = Vec::new();
        loop {
            let Some(dir) = own.pop().or_else(|| self.wait()) else { return totals };
            self.read(dir, &mut buffer, &mut own, &mut totals);
            if own.len() > 1 && self.idle.load(Relaxed) > 0 {
                // The oldest folders are nearest the top, so they hold the most work.
                let half = own.len() / 2;
                self.queue.lock().unwrap().dirs.extend(own.drain(..half));
                self.ready.notify_all();
            }
        }
    }

    fn wait(&self) -> Option<Vec<u8>> {
        let mut queue = self.queue.lock().unwrap();
        queue.active -= 1;
        loop {
            if let Some(dir) = queue.dirs.pop() {
                queue.active += 1;
                return Some(dir);
            }
            if queue.active == 0 {
                self.ready.notify_all();
                return None;
            }
            self.idle.fetch_add(1, Relaxed);
            queue = self.ready.wait(queue).unwrap();
            self.idle.fetch_sub(1, Relaxed);
        }
    }

    fn read(&self, dir: Vec<u8>, buffer: &mut [u8], subfolders: &mut Vec<Vec<u8>>, totals: &mut Totals) {
        let want = AttrList {
            count: 5,
            reserved: 0,
            common: ATTR_CMN_RETURNED_ATTRS | ATTR_CMN_ERROR | ATTR_CMN_NAME | ATTR_CMN_OBJTYPE | ATTR_CMN_MODTIME | ATTR_CMN_FILEID,
            volume: 0,
            dir: 0,
            file: ATTR_FILE_LINKCOUNT | ATTR_FILE_ALLOCSIZE,
            fork: ATTR_CMNEXT_PRIVATESIZE,
        };
        let path = CString::new(dir).expect("names hold no zero byte");
        let flags = libc::O_RDONLY | libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC;
        let fd = unsafe { libc::open(path.as_ptr(), flags) };
        if fd < 0 {
            totals.unreadable += 1;
            return;
        }
        let mut about: libc::stat = unsafe { std::mem::zeroed() };
        // Another volume mounted here is not part of the folder.
        let foreign = unsafe { libc::fstat(fd, &mut about) } != 0 || about.st_dev != self.device;
        loop {
            if foreign {
                break;
            }
            let found = unsafe { getattrlistbulk(fd, &want, buffer.as_mut_ptr().cast(), buffer.len(), FSOPT_PACK_INVAL_ATTRS | FSOPT_ATTR_CMN_EXTENDED) };
            if found <= 0 {
                totals.unreadable += u32::from(found < 0);
                break;
            }
            let mut at = 0;
            for _ in 0..found {
                let length = word(buffer, at) as usize;
                let entry = &buffer[at..at + length];
                at += length;
                let whole = length >= DIR_ENTRY && word(entry, ERROR) == 0;
                let folder = whole && word(entry, TYPE) == VDIR;
                if !whole || (!folder && length < FILE_ENTRY) {
                    totals.unreadable += 1;
                    continue;
                }
                totals.newest = totals.newest.max(long(entry, TIME));
                if folder {
                    let start = NAME + word(entry, NAME) as usize;
                    let name = &entry[start..start + word(entry, NAME + 4) as usize - 1];
                    let mut sub = Vec::with_capacity(path.as_bytes().len() + 1 + name.len());
                    sub.extend_from_slice(path.as_bytes());
                    sub.push(b'/');
                    sub.extend_from_slice(name);
                    subfolders.push(sub);
                    continue;
                }
                let size = long(entry, SIZE);
                let known = word(entry, RETURNED_FORK) & ATTR_CMNEXT_PRIVATESIZE != 0;
                let private = if known { long(entry, PRIVATE) } else { size };
                let links = word(entry, LINKS);
                if links > 1 && word(entry, TYPE) == VREG {
                    self.link(long(entry, INODE) as u64, links, size, private, totals);
                } else {
                    totals.allocated += size;
                    totals.private += private;
                }
            }
        }
        unsafe { libc::close(fd) };
    }

    /// A file with several names is counted once, and is freed only when its last name goes.
    fn link(&self, inode: u64, links: u32, size: i64, private: i64, totals: &mut Totals) {
        let mut seen = self.links.lock().unwrap();
        let left = match seen.get_mut(&inode) {
            Some(entry) => {
                entry.0 -= 1;
                entry.0
            }
            None => {
                totals.allocated += size;
                seen.insert(inode, (links - 1, (private / 4096) as u32));
                links - 1
            }
        };
        if left == 0 && let Some((_, blocks)) = seen.remove(&inode) {
            totals.private += i64::from(blocks) * 4096;
        }
    }
}

fn word(bytes: &[u8], at: usize) -> u32 {
    u32::from_ne_bytes(bytes[at..at + 4].try_into().unwrap())
}

fn long(bytes: &[u8], at: usize) -> i64 {
    i64::from_ne_bytes(bytes[at..at + 8].try_into().unwrap())
}
