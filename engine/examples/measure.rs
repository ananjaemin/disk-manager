//! What it costs to measure a folder: `cargo run --release --example measure -- <threads> <folder>...`
use disk_manager::{measure::measure, render::size_text, types::Size};
use std::time::Instant;

fn cpu() -> f64 {
    let mut u: libc::rusage = unsafe { std::mem::zeroed() };
    unsafe { libc::getrusage(libc::RUSAGE_SELF, &mut u) };
    let seconds = |t: libc::timeval| t.tv_sec as f64 + t.tv_usec as f64 / 1e6;
    seconds(u.ru_utime) + seconds(u.ru_stime)
}

fn main() {
    let mut args = std::env::args().skip(1);
    let threads = args.next().and_then(|n| n.parse().ok()).expect("a number of threads");
    for folder in args {
        let (start, before) = (Instant::now(), cpu());
        let m = measure(&folder, threads);
        let size = size_text(Size { min: m.min, max: m.max });
        println!("{size:<14} {:6.1}s  cpu {:6.1}s  unreadable {}  {folder}", start.elapsed().as_secs_f64(), cpu() - before, m.unreadable);
    }
}
