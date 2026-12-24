//! What each part of a scan costs: `cargo run --release --example costs`
use disk_manager::{collect::worktrees::find_repos, config, containers::Containers, history::{History, t3_threads}, usage::Usage, util::home};
use std::time::Instant;

fn cpu() -> f64 {
    let mut u: libc::rusage = unsafe { std::mem::zeroed() };
    unsafe { libc::getrusage(libc::RUSAGE_SELF, &mut u) };
    let seconds = |t: libc::timeval| t.tv_sec as f64 + t.tv_usec as f64 / 1e6;
    seconds(u.ru_utime) + seconds(u.ru_stime)
}

fn cost<T>(name: &str, work: impl FnOnce() -> T) -> T {
    let (start, before) = (Instant::now(), cpu());
    let result = work();
    println!("{name:<22} {:6.2}s  cpu {:6.2}s", start.elapsed().as_secs_f64(), cpu() - before);
    result
}

fn main() {
    let config = config::load(&config::config_file()).unwrap();
    let usage = cost("programs in use", || Usage::read(&config)).unwrap();
    println!("{} mounts", cost("containers", Containers::read).mounts.len());
    cost("one folder in use", || usage.of(&home("Library")));
    cost("T3 Code threads", || t3_threads(&home(".t3/userdata/statev2.sqlite"))).unwrap();
    cost("all agent history", || History::read(&mut |w| println!("{w}")));
    println!("{} repositories", cost("finding repositories", || find_repos(&config.repo_roots)).len());
}
