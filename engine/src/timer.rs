use crate::process::cmd;
use crate::util::{Result, exists, home, parent, tilde};

const LABEL: &str = "disk-manager.sample";

/// Only free space is recorded in the background: a launch agent may not read folders like Documents.
pub fn set(on: bool) -> Result<String> {
    let plist = home(&format!("Library/LaunchAgents/{LABEL}.plist"));
    let domain = format!("gui/{}", unsafe { libc::getuid() });
    if exists(&plist) {
        cmd("/bin/launchctl", &["bootout", &format!("{domain}/{LABEL}")]).output();
        std::fs::remove_file(&plist).map_err(|e| format!("{plist}: {e}"))?;
    }
    if !on {
        return Ok("Timer is off.".into());
    }
    let program = std::env::current_exe().map_err(|e| e.to_string())?;
    let program = program.to_string_lossy().replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    let text = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>Label</key><string>{LABEL}</string>
	<key>ProgramArguments</key><array><string>{program}</string><string>sample</string></array>
	<key>StartInterval</key><integer>3600</integer>
	<key>RunAtLoad</key><true/>
	<key>ProcessType</key><string>Background</string>
</dict>
</plist>
"#
    );
    std::fs::create_dir_all(parent(&plist)).and_then(|()| std::fs::write(&plist, text)).map_err(|e| format!("{plist}: {e}"))?;
    cmd("/bin/launchctl", &["bootstrap", &domain, &plist]).must()?;
    Ok(format!("Timer is on: {}", tilde(&plist)))
}
