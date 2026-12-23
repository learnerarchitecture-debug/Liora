//! Small desktop-only UI preferences and per-user OS integration.
//!
//! Stored as JSON in the app's data folder (`%APPDATA%\Liora\ui_prefs.json`
//! on Windows, `~/.local/share/liora` style on Linux depending on
//! `default_data_dir`). Nothing here leaves the device and nothing is sent
//! over the network. "Launch at login" is strictly opt-in and off by default.

use std::path::Path;

#[cfg(not(target_os = "windows"))]
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct UiPrefs {
    /// Open the download folder when a receive completes (off by default).
    pub auto_open_folder: bool,
    /// Start Liora when the user signs in (off by default).
    pub launch_at_login: bool,
}

impl UiPrefs {
    pub fn load(data_dir: &Path) -> Self {
        let path = data_dir.join("ui_prefs.json");
        std::fs::read_to_string(&path)
            .ok()
            .and_then(|raw| serde_json::from_str::<UiPrefs>(&raw).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, data_dir: &Path) {
        let _ = std::fs::create_dir_all(data_dir);
        let path = data_dir.join("ui_prefs.json");
        if let Ok(json) = serde_json::to_string_pretty(self) {
            let _ = std::fs::write(path, json);
        }
    }
}

/// Apply or remove the per-user launch-at-login entry.
///
/// Windows: `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` value
/// `Liora` pointing at this executable.
/// Linux: `~/.config/autostart/liora.desktop`.
pub fn apply_launch_at_login(enabled: bool) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let key = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
        if enabled {
            let exe = std::env::current_exe()
                .map_err(|e| format!("Couldn't locate the Liora executable: {e}"))?;
            let quoted = format!("\"{}\"", exe.display());
            let output = std::process::Command::new("reg.exe")
                .args(["add", key, "/v", "Liora", "/t", "REG_SZ", "/d", &quoted, "/f"])
                .creation_flags(CREATE_NO_WINDOW)
                .output()
                .map_err(|e| format!("Couldn't update the startup entry: {e}"))?;
            if output.status.success() {
                Ok(())
            } else {
                Err(String::from_utf8_lossy(&output.stderr).trim().to_string())
            }
        } else {
            let output = std::process::Command::new("reg.exe")
                .args(["delete", key, "/v", "Liora", "/f"])
                .creation_flags(CREATE_NO_WINDOW)
                .output()
                .map_err(|e| format!("Couldn't update the startup entry: {e}"))?;
            // Deleting a value that does not exist is fine for our purposes.
            if output.status.success()
                || String::from_utf8_lossy(&output.stderr).contains("unable to find")
            {
                Ok(())
            } else {
                Err(String::from_utf8_lossy(&output.stderr).trim().to_string())
            }
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        let config_home = std::env::var_os("XDG_CONFIG_HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .or_else(|| {
                std::env::var_os("HOME")
                    .filter(|v| !v.is_empty())
                    .map(|home| PathBuf::from(home).join(".config"))
            })
            .ok_or_else(|| "Couldn't locate the user configuration folder.".to_string())?;
        let autostart = config_home.join("autostart");
        let desktop_file = autostart.join("liora.desktop");
        if enabled {
            let exe = std::env::current_exe()
                .map_err(|e| format!("Couldn't locate the Liora executable: {e}"))?;
            std::fs::create_dir_all(&autostart)
                .map_err(|e| format!("Couldn't create the autostart folder: {e}"))?;
            let entry = format!(
                "[Desktop Entry]\nType=Application\nName=Liora\nComment=Private LAN file transfer\nExec=\"{}\"\nTerminal=false\nX-GNOME-Autostart-enabled=true\n",
                exe.display()
            );
            std::fs::write(&desktop_file, entry)
                .map_err(|e| format!("Couldn't write the autostart entry: {e}"))?;
            Ok(())
        } else {
            match std::fs::remove_file(&desktop_file) {
                Ok(()) => Ok(()),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
                Err(e) => Err(format!("Couldn't remove the autostart entry: {e}")),
            }
        }
    }
}
