//! Start OneClip automatically when you log in, via a per-user LaunchAgent:
//! `~/Library/LaunchAgents/dev.local.oneclip.plist`.
//! No admin rights needed; macOS lists it under Login Items › Allow in the Background.

use std::path::PathBuf;

const LABEL: &str = "dev.local.oneclip";

fn agent_path() -> Option<PathBuf> {
    Some(dirs::home_dir()?.join("Library/LaunchAgents").join(format!("{LABEL}.plist")))
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

/// The running executable, but only when it lives inside a `.app` bundle
/// (so a `cargo run` build never registers itself).
fn bundled_exe() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?.canonicalize().ok()?;
    exe.to_string_lossy().contains(".app/Contents/MacOS/").then_some(exe)
}

fn plist(exe: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>Label</key><string>{LABEL}</string>
  <key>ProgramArguments</key><array><string>{}</string></array>
  <key>RunAtLoad</key><true/>
  <key>KeepAlive</key><false/>
  <key>ProcessType</key><string>Interactive</string>
  <key>LimitLoadToSessionType</key><string>Aqua</string>
</dict></plist>
"#,
        xml_escape(exe)
    )
}

/// Turn start-at-login on or off. Returns false if it couldn't be changed.
pub fn set_enabled(on: bool) -> bool {
    if !cfg!(target_os = "macos") {
        return false;
    }
    let Some(path) = agent_path() else { return false };
    if !on {
        return std::fs::remove_file(&path).is_ok() || !path.exists();
    }
    let Some(exe) = bundled_exe() else { return false };
    let body = plist(&exe.to_string_lossy());
    // Rewrite only when something changed (e.g. the app was moved to /Applications).
    if std::fs::read_to_string(&path).ok().as_deref() == Some(body.as_str()) {
        return true;
    }
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    std::fs::write(&path, body).is_ok()
}

/// Apply the saved choice at startup. First launch defaults to on.
pub fn sync_at_startup() -> bool {
    let on = crate::settings::load_launch_at_login().unwrap_or_else(|| {
        crate::settings::save_launch_at_login(true);
        true
    });
    set_enabled(on);
    on
}

#[cfg(test)]
mod tests {
    #[test]
    fn plist_escapes_path() {
        let p = super::plist("/Apps/R&D <x>/OneClip.app/Contents/MacOS/OneClip");
        assert!(p.contains("/Apps/R&amp;D &lt;x&gt;/OneClip.app"));
        assert!(p.contains("<key>RunAtLoad</key><true/>"));
    }
}
