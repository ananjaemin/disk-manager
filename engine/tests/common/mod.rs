#![allow(dead_code)]
use std::fs;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};

/// A folder that is removed when the test ends.
pub struct Temp(pub String);

impl Temp {
    pub fn new() -> Temp {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let name = format!("disk-manager-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
        let path = fs::canonicalize(std::env::temp_dir()).unwrap().join(name);
        fs::create_dir_all(&path).unwrap();
        Temp(path.into_os_string().into_string().unwrap())
    }

    pub fn at(&self, rest: &str) -> String {
        format!("{}/{rest}", self.0)
    }

    pub fn dir(&self, rest: &str) -> String {
        let path = self.at(rest);
        fs::create_dir_all(&path).unwrap();
        path
    }

    pub fn file(&self, rest: &str, text: &str) -> String {
        let path = self.at(rest);
        fs::create_dir_all(Path::new(&path).parent().unwrap()).unwrap();
        fs::write(&path, text).unwrap();
        path
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

pub fn sh(program: &str, args: &[&str]) -> String {
    sh_in("/", program, args)
}

pub fn sh_in(cwd: &str, program: &str, args: &[&str]) -> String {
    let out = Command::new(program).args(args).current_dir(cwd).output().unwrap();
    assert!(out.status.success(), "{program} {args:?}: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8(out.stdout).unwrap().trim().to_string()
}

/// A program working in a folder until dropped.
pub struct Worker(Child);

impl Worker {
    pub fn new(folder: &str) -> Worker {
        Worker(Command::new("sleep").arg("60").current_dir(folder).stdout(Stdio::null()).spawn().unwrap())
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
