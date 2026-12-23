//! Asks macOS which folders changed since an earlier scan, so the rest need not be measured again.

use std::ffi::{CStr, CString, c_char, c_void};
use std::sync::mpsc::{Sender, channel};
use std::time::Duration;

type Ref = *const c_void;

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    static kCFTypeArrayCallBacks: c_void;
    fn CFStringCreateWithCString(alloc: Ref, text: *const c_char, encoding: u32) -> Ref;
    fn CFStringGetCString(string: Ref, buffer: *mut c_char, size: isize, encoding: u32) -> u8;
    fn CFArrayCreate(alloc: Ref, values: *const Ref, count: isize, callbacks: *const c_void) -> Ref;
    fn CFUUIDCreateString(alloc: Ref, uuid: Ref) -> Ref;
    fn CFRelease(object: Ref);
}

#[repr(C)]
struct StreamContext {
    version: isize,
    info: *mut c_void,
    retain: Ref,
    release: Ref,
    describe: Ref,
}

type Callback = extern "C" fn(Ref, *mut c_void, usize, *const *const c_char, *const u32, *const u64);

#[link(name = "CoreServices", kind = "framework")]
unsafe extern "C" {
    fn FSEventsGetCurrentEventId() -> u64;
    fn FSEventsCopyUUIDForDevice(device: i32) -> Ref;
    fn FSEventStreamCreate(alloc: Ref, callback: Callback, context: *const StreamContext, paths: Ref, since: u64, latency: f64, flags: u32) -> Ref;
    fn FSEventStreamSetDispatchQueue(stream: Ref, queue: Ref);
    fn FSEventStreamStart(stream: Ref) -> u8;
    fn FSEventStreamStop(stream: Ref);
    fn FSEventStreamInvalidate(stream: Ref);
    fn FSEventStreamRelease(stream: Ref);
    fn dispatch_queue_create(label: *const c_char, attributes: Ref) -> Ref;
    fn dispatch_sync_f(queue: Ref, context: *mut c_void, work: extern "C" fn(*mut c_void));
    fn dispatch_release(queue: Ref);
}

const UTF8: u32 = 0x0800_0100;
const MUST_SCAN_SUBFOLDERS: u32 = 0x1;
const IDS_WRAPPED: u32 = 0x8;
const HISTORY_DONE: u32 = 0x10;

/// The point in time to ask about next.
pub fn current() -> u64 {
    unsafe { FSEventsGetCurrentEventId() }
}

/// Names the change log of a volume. It differs after the log was erased, which makes old points useless.
pub fn log_of(device: i32) -> Option<String> {
    unsafe {
        let uuid = FSEventsCopyUUIDForDevice(device);
        if uuid.is_null() {
            return None;
        }
        let string = CFUUIDCreateString(std::ptr::null(), uuid);
        let mut buffer = [0 as c_char; 64];
        let ok = CFStringGetCString(string, buffer.as_mut_ptr(), 64, UTF8) != 0;
        CFRelease(string);
        CFRelease(uuid);
        ok.then(|| CStr::from_ptr(buffer.as_ptr()).to_string_lossy().into_owned())
    }
}

enum Message {
    Changed(String, bool),
    Lost,
    Done,
}

extern "C" fn receive(_: Ref, info: *mut c_void, count: usize, paths: *const *const c_char, flags: *const u32, _: *const u64) {
    let send = unsafe { &*(info as *const Sender<Message>) };
    for i in 0..count {
        let flag = unsafe { *flags.add(i) };
        let message = if flag & IDS_WRAPPED != 0 {
            Message::Lost
        } else if flag & HISTORY_DONE != 0 {
            Message::Done
        } else {
            let path = unsafe { CStr::from_ptr(*paths.add(i)) }.to_string_lossy();
            Message::Changed(path.trim_end_matches('/').to_string(), flag & MUST_SCAN_SUBFOLDERS != 0)
        };
        let _ = send.send(message);
    }
}

extern "C" fn nothing(_: *mut c_void) {}

/// Calls `each` with every folder under `paths` whose entries changed after `since`, and whether
/// anything below it may have changed too.
/// False when the answer may be incomplete, so nothing may be assumed unchanged.
pub fn changed_since(paths: &[String], since: u64, wait: Duration, mut each: impl FnMut(&str, bool)) -> bool {
    if paths.is_empty() {
        return true;
    }
    if since == 0 || since > current() {
        return false;
    }
    let (send, messages) = channel::<Message>();
    let send = Box::new(send);
    unsafe {
        let strings: Vec<Ref> = paths
            .iter()
            .filter_map(|p| CString::new(p.as_str()).ok())
            .map(|p| CFStringCreateWithCString(std::ptr::null(), p.as_ptr(), UTF8))
            .collect();
        if strings.len() != paths.len() || strings.iter().any(|s| s.is_null()) {
            return false;
        }
        let list = CFArrayCreate(std::ptr::null(), strings.as_ptr(), strings.len() as isize, &raw const kCFTypeArrayCallBacks);
        strings.iter().for_each(|s| CFRelease(*s));
        let context = StreamContext {
            version: 0,
            info: (&raw const *send).cast_mut().cast(),
            retain: std::ptr::null(),
            release: std::ptr::null(),
            describe: std::ptr::null(),
        };
        let stream = FSEventStreamCreate(std::ptr::null(), receive, &context, list, since, 0.0, 0);
        CFRelease(list);
        if stream.is_null() {
            return false;
        }
        let queue = dispatch_queue_create(c"disk-manager.events".as_ptr(), std::ptr::null());
        FSEventStreamSetDispatchQueue(stream, queue);
        let mut complete = false;
        if FSEventStreamStart(stream) != 0 {
            loop {
                match messages.recv_timeout(wait) {
                    Ok(Message::Changed(path, deep)) => each(&path, deep),
                    Ok(Message::Done) => {
                        complete = true;
                        break;
                    }
                    Ok(Message::Lost) | Err(_) => break,
                }
            }
            FSEventStreamStop(stream);
        }
        FSEventStreamInvalidate(stream);
        FSEventStreamRelease(stream);
        // A callback may still be running; it must finish before `send` goes away.
        dispatch_sync_f(queue, std::ptr::null_mut(), nothing);
        dispatch_release(queue);
        complete
    }
}
