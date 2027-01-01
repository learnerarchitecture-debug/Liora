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
    /// Opt-in command run through the system shell once each time a transfer
    /// completes (empty = never run). `LIORA_DOWNLOAD_ROOT` is set in the
    /// command's environment. Off by default; only commands the user trusts.
    pub post_transfer_command: String,
    /// Start Liora when the user signs in (off by default).
    pub launch_at_login: bool,
    /// Appearance theme: `"system"` (default), `"light"`, or `"dark"`.
    pub theme_mode: String,
    /// Reduce motion (default: follow the OS / off).
    pub reduced_motion: bool,
    /// UI language tag (English ships in v1.0; `"en"` default).
    pub language: String,
}

impl UiPrefs {
    /// Resolved theme mode, tolerating unknown/missing values.
    pub fn theme(&self) -> ThemeMode {
        match self.theme_mode.as_str() {
            "light" => ThemeMode::Light,
            "dark" => ThemeMode::Dark,
            _ => ThemeMode::System,
        }
    }
}

/// User-selected appearance theme.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ThemeMode {
    /// Follow the OS theme.
    #[default]
    System,
    Light,
    Dark,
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
            // Crash-safe: write a temp file, flush, then atomically rename over
            // the real one so a power cut can never leave a truncated prefs file.
            let _ = atomic_write_bytes(&path, json.as_bytes());
        }
    }
}

/// Write `bytes` to `path` via a temporary file + atomic rename (crash-safe).
/// Best effort; UI preferences are not critical enough to surface errors.
fn atomic_write_bytes(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let tmp = path.with_extension(format!(
        "tmp-{}-{:?}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(bytes)?;
        let _ = f.sync_all();
    }
    std::fs::rename(&tmp, path)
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
                .args([
                    "add", key, "/v", "Liora", "/t", "REG_SZ", "/d", &quoted, "/f",
                ])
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

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("liora-prefs-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn defaults_are_off_and_system_theme() {
        let prefs = UiPrefs::default();
        assert!(!prefs.auto_open_folder);
        assert!(!prefs.launch_at_login);
        assert!(!prefs.reduced_motion);
        assert_eq!(prefs.theme_mode, "");
        assert_eq!(prefs.theme(), ThemeMode::System);
        assert_eq!(prefs.language, "");
        assert_eq!(prefs.post_transfer_command, "");
    }

    #[test]
    fn save_and_load_round_trips_all_fields() {
        let dir = temp_dir("roundtrip");
        let prefs = UiPrefs {
            auto_open_folder: true,
            post_transfer_command: "notify-send done".into(),
            launch_at_login: true,
            theme_mode: "light".into(),
            reduced_motion: true,
            language: "en".into(),
        };
        prefs.save(&dir);
        let loaded = UiPrefs::load(&dir);
        assert!(loaded.auto_open_folder);
        assert_eq!(loaded.post_transfer_command, "notify-send done");
        assert!(loaded.launch_at_login);
        assert!(loaded.reduced_motion);
        assert_eq!(loaded.theme_mode, "light");
        assert_eq!(loaded.theme(), ThemeMode::Light);
        assert_eq!(loaded.language, "en");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn theme_mode_parsing_is_tolerant() {
        let mut prefs = UiPrefs {
            theme_mode: "dark".into(),
            ..Default::default()
        };
        assert_eq!(prefs.theme(), ThemeMode::Dark);
        prefs.theme_mode = "light".into();
        assert_eq!(prefs.theme(), ThemeMode::Light);
        prefs.theme_mode = "system".into();
        assert_eq!(prefs.theme(), ThemeMode::System);
        prefs.theme_mode = "solarized".into();
        assert_eq!(prefs.theme(), ThemeMode::System);
    }

    #[test]
    fn missing_or_corrupt_prefs_fall_back_to_defaults() {
        let dir = temp_dir("corrupt");
        // Missing file.
        let loaded = UiPrefs::load(&dir);
        assert!(!loaded.auto_open_folder);
        assert_eq!(loaded.theme(), ThemeMode::System);
        // Corrupt JSON.
        std::fs::write(dir.join("ui_prefs.json"), b"{not json").unwrap();
        let loaded = UiPrefs::load(&dir);
        assert!(!loaded.auto_open_folder);
        assert_eq!(loaded.theme(), ThemeMode::System);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn older_prefs_without_new_fields_load_with_defaults() {
        let dir = temp_dir("partial");
        std::fs::write(dir.join("ui_prefs.json"), br#"{"auto_open_folder": true}"#).unwrap();
        let loaded = UiPrefs::load(&dir);
        assert!(loaded.auto_open_folder);
        assert!(!loaded.reduced_motion);
        assert_eq!(loaded.theme(), ThemeMode::System);
        assert_eq!(loaded.language, "");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
