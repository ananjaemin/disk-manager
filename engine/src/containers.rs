//! Which folders the running containers use. One that only mounts a folder keeps nothing open in it on the Mac.

use crate::process::cmd;
use crate::util::{Result, children, exists, home, read_json, real, same, tilde};
use serde::Deserialize;
use std::collections::BTreeSet;
use std::io::ErrorKind;
use std::os::unix::net::UnixStream;

#[derive(Debug, Default)]
pub struct Containers {
    /// A folder or file on this Mac, and the container that mounts it.
    pub mounts: Vec<(String, String)>,
    /// What gave no answer, so "no container uses it" is not proven.
    pub failed: Vec<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Container {
    names: Vec<String>,
    mounts: Vec<Mount>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Mount {
    source: String,
}

impl Containers {
    pub fn read() -> Containers {
        Containers::ask("/var/run/docker.sock", &home(".docker/contexts/meta"))
    }

    /// Docker Desktop, OrbStack, Colima and Rancher Desktop each add a context that names their socket.
    pub fn ask(usual: &str, contexts: &str) -> Containers {
        let mut found = Containers::default();
        let mut sockets = BTreeSet::from([resolved(usual)]);
        for file in children(contexts).iter().map(|c| format!("{c}/meta.json")).filter(|f| exists(f)) {
            match read_json::<serde_json::Value>(&file) {
                // Containers on another computer mount the folders of that one.
                Ok(about) => {
                    let socket = about["Endpoints"]["docker"]["Host"].as_str().and_then(|host| host.strip_prefix("unix://"));
                    sockets.extend(socket.map(resolved));
                }
                Err(_) => found.failed.push(tilde(&file)),
            }
        }
        for socket in sockets {
            match mounts(&socket) {
                Ok(some) => found.mounts.extend(some),
                Err(_) => found.failed.push(tilde(&socket)),
            }
        }
        found
    }
}

/// Two names for one socket must not count twice.
fn resolved(path: &str) -> String {
    same(real(path).unwrap_or_else(|| path.to_string()))
}

fn mounts(socket: &str) -> Result<Vec<(String, String)>> {
    match UnixStream::connect(socket) {
        // Nobody listens, so nothing runs there.
        Err(e) if matches!(e.kind(), ErrorKind::NotFound | ErrorKind::ConnectionRefused) => return Ok(vec![]),
        other => other.map_err(|e| e.to_string())?,
    };
    let list = cmd("/usr/bin/curl", &["-q", "-sS", "--fail", "--max-time", "10", "--unix-socket", socket, "http://localhost/containers/json"]).must()?;
    let running: Vec<Container> = serde_json::from_str(&list).map_err(|e| e.to_string())?;
    let mut found = Vec::new();
    for container in running {
        let name = container.names.first().map_or("a container", |n| n.trim_start_matches('/'));
        // Docker Desktop can give the path that its own virtual machine sees.
        let paths = container.mounts.iter().map(|m| m.source.strip_prefix("/host_mnt").unwrap_or(&m.source));
        found.extend(paths.map(|path| (resolved(path), name.to_string())));
    }
    Ok(found)
}
