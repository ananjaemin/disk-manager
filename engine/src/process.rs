//! Runs other programs without holding more of their output than needed.

use crate::util::Result;
use std::io::{BufRead, BufReader, Read};
use std::os::unix::process::CommandExt;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicI32, AtomicU32, Ordering::Relaxed, Ordering::SeqCst};
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::time::Duration;

/// How much longer than usual other programs may take.
static PATIENCE: AtomicU32 = AtomicU32::new(1);

/// The process group of the program that runs now, or zero.
static RUNNING: AtomicI32 = AtomicI32::new(0);

/// Programs run in their own group so a timeout can stop all of it. That also hides Ctrl-C from them,
/// so pass it on: a delete must not go on after its owner was stopped.
pub fn stop_together() {
    extern "C" fn pass_on(signal: i32) {
        unsafe {
            let group = RUNNING.load(SeqCst);
            if group > 0 {
                libc::killpg(group, signal);
                // Time to put things in order, but not to go on.
                libc::usleep(300_000);
                libc::killpg(group, libc::SIGKILL);
            }
            libc::signal(signal, libc::SIG_DFL);
            libc::raise(signal);
        }
    }
    for signal in [libc::SIGINT, libc::SIGTERM, libc::SIGHUP] {
        unsafe { libc::signal(signal, pass_on as extern "C" fn(i32) as libc::sighandler_t) };
    }
}

pub struct Ended {
    /// None when it could not start or was stopped.
    pub code: Option<i32>,
    pub stderr: String,
}

pub struct Run<'a> {
    program: &'a str,
    args: Vec<&'a str>,
    cwd: Option<&'a str>,
    timeout: Duration,
    input: Vec<u8>,
}

pub fn cmd<'a>(program: &'a str, args: &[&'a str]) -> Run<'a> {
    Run { program, args: args.to_vec(), cwd: None, timeout: Duration::from_secs(60), input: vec![] }
}

impl<'a> Run<'a> {
    pub fn args(mut self, args: &[&'a str]) -> Self {
        self.args.extend(args);
        self
    }

    pub fn cwd(mut self, dir: &'a str) -> Self {
        self.cwd = Some(dir);
        self
    }

    pub fn minutes(mut self, minutes: u64) -> Self {
        self.timeout = Duration::from_secs(minutes * 60);
        self
    }

    /// What the program reads. Unlike arguments, no other program can see it.
    pub fn input(mut self, input: Vec<u8>) -> Self {
        self.input = input;
        self
    }

    /// Calls `each` with every piece of output between `end` bytes.
    pub fn split(&self, end: u8, mut each: impl FnMut(&str)) -> Ended {
        let mut command = Command::new(self.program);
        // English messages, but UTF-8: under `C`, ps escapes names like `새 폴더`.
        command.args(&self.args).env("LC_ALL", "en_US.UTF-8").env("GIT_OPTIONAL_LOCKS", "0");
        command.stdin(if self.input.is_empty() { Stdio::null() } else { Stdio::piped() }).stdout(Stdio::piped()).stderr(Stdio::piped()).process_group(0);
        if let Some(dir) = self.cwd {
            command.current_dir(dir);
        }
        let mut child = match command.spawn() {
            Ok(child) => child,
            Err(e) => return Ended { code: None, stderr: format!("{}: {e}", self.program) },
        };
        let group = child.id() as i32;
        RUNNING.store(group, SeqCst);
        let (mut out, mut err) = (BufReader::new(child.stdout.take().unwrap()), child.stderr.take().unwrap());
        let stdin = child.stdin.take();
        let (done, waiting) = channel::<()>();
        let timeout = self.timeout * PATIENCE.load(Relaxed);
        let small = || std::thread::Builder::new().stack_size(64 * 1024);
        let (stderr, clean) = std::thread::scope(|s| {
            // The child is reaped only after this thread ends, so its group id is not used again.
            let watch = small().spawn_scoped(s, move || {
                let late = waiting.recv_timeout(timeout) == Err(RecvTimeoutError::Timeout);
                if late {
                    unsafe { libc::killpg(group, libc::SIGKILL) };
                }
                late
            });
            if let Some(mut stdin) = stdin {
                let _ = small().spawn_scoped(s, move || std::io::Write::write_all(&mut stdin, &self.input));
            }
            let errors = small().spawn_scoped(s, move || {
                let mut text = Vec::new();
                let _ = (&mut err).take(8192).read_to_end(&mut text);
                let _ = std::io::copy(&mut err, &mut std::io::sink());
                String::from_utf8_lossy(&text).into_owned()
            });
            let mut piece = Vec::new();
            let mut clean = true;
            loop {
                piece.clear();
                match out.read_until(end, &mut piece) {
                    Ok(0) => break,
                    Ok(_) => {
                        if piece.last() == Some(&end) {
                            piece.pop();
                        }
                        each(&String::from_utf8_lossy(&piece));
                    }
                    Err(_) => {
                        clean = false;
                        break;
                    }
                }
            }
            // It may go on after closing its output. Wait for its end without taking its number away.
            let mut info: libc::siginfo_t = unsafe { std::mem::zeroed() };
            while unsafe { libc::waitid(libc::P_PID, group as u32, &mut info, libc::WEXITED | libc::WNOWAIT) } != 0
                && std::io::Error::last_os_error().kind() == std::io::ErrorKind::Interrupted
            {}
            let stderr = errors.map(|t| t.join().unwrap_or_default()).unwrap_or_default();
            drop(done);
            let late = watch.map(|t| t.join().unwrap_or(true)).unwrap_or(true);
            (stderr, clean && !late)
        });
        RUNNING.store(0, SeqCst);
        let code = child.wait().ok().and_then(|status| status.code());
        Ended { code: if clean { code } else { None }, stderr }
    }

    pub fn output(&self) -> (Ended, String) {
        let mut text = String::new();
        let ended = self.split(b'\n', |line| {
            text.push_str(line);
            text.push('\n');
        });
        (ended, text)
    }

    /// A failure is an error: use this where a wrong answer could lead to a deletion.
    pub fn must(&self) -> Result<String> {
        let (ended, text) = self.output();
        self.check(ended).map(|()| text.trim().to_string())
    }

    pub fn must_split(&self, end: u8, each: impl FnMut(&str)) -> Result<()> {
        let ended = self.split(end, each);
        self.check(ended)
    }

    fn check(&self, ended: Ended) -> Result<()> {
        if ended.code == Some(0) {
            return Ok(());
        }
        let why = ended.stderr.trim().lines().next().map(str::to_string);
        let why = why.unwrap_or_else(|| ended.code.map_or("it was stopped".into(), |c| format!("exit {c}")));
        Err(format!("{} {} failed: {why}", self.program, self.args.iter().find(|a| !a.starts_with('-') && !a.contains('=')).unwrap_or(&"")))
    }
}

/// Gives way to everything else on the Mac. `background` also moves the work to the efficiency
/// cores and slows its disk access, for scans nobody is waiting for.
pub fn be_polite(background: bool) {
    const PRIO_DARWIN_PROCESS: i32 = 4;
    const PRIO_DARWIN_BG: i32 = 0x1000;
    const IOPOL_TYPE_DISK: i32 = 0;
    const IOPOL_TYPE_VFS_MATERIALIZE_DATALESS_FILES: i32 = 3;
    const IOPOL_UTILITY: i32 = 4;
    unsafe extern "C" {
        fn setiopolicy_np(kind: i32, scope: i32, policy: i32) -> i32;
    }
    unsafe {
        libc::setpriority(libc::PRIO_PROCESS, 0, 10);
        // Looking at a folder must never download it from iCloud.
        setiopolicy_np(IOPOL_TYPE_VFS_MATERIALIZE_DATALESS_FILES, 0, 1);
        setiopolicy_np(IOPOL_TYPE_DISK, 0, IOPOL_UTILITY);
        if background {
            PATIENCE.store(20, Relaxed);
            libc::setpriority(PRIO_DARWIN_PROCESS, 0, PRIO_DARWIN_BG);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failures_and_timeouts_are_never_a_success() {
        assert_eq!(cmd("true", &[]).output().0.code, Some(0));
        assert_eq!(cmd("no-such-program", &[]).output().0.code, None);
        assert!(cmd("sh", &["-c", "echo why >&2; exit 3"]).must().unwrap_err().ends_with("failed: why"));
        let mut slow = cmd("sh", &["-c", "echo part; sleep 20"]);
        slow.timeout = Duration::from_millis(200);
        let (ended, text) = slow.output();
        assert_eq!((ended.code, text.as_str()), (None, "part\n"));
        // The limit also holds for a program that closed its output.
        let mut quiet = cmd("sh", &["-c", "exec >&- 2>&-; sleep 20"]);
        quiet.timeout = Duration::from_millis(200);
        let start = std::time::Instant::now();
        assert_eq!(quiet.output().0.code, None);
        assert!(start.elapsed() < Duration::from_secs(5));
    }

    #[test]
    fn input_longer_than_a_pipe_arrives() {
        let long = vec![b'x'; 300_000];
        assert_eq!(cmd("wc", &["-c"]).input(long).must().unwrap(), "300000");
    }

    #[test]
    fn output_is_split_without_losing_the_last_piece() {
        let mut found = Vec::new();
        cmd("printf", &["a\\0b c\\0d"]).split(0, |p| found.push(p.to_string()));
        assert_eq!(found, ["a", "b c", "d"]);
    }
}
