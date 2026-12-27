//! Thin, defensive wrapper around the frozen `liora-core` engine API.
//!
//! All communication goes through the JSON contract (`snapshot_json`,
//! `command_json`). Engine failures are converted into `Err(String)` values and
//! surfaced as in-app banners/toasts; nothing in the UI panics on engine error.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};

use liora_core::{Engine, EngineConfig};
use serde_json::{Value, json};

use crate::model::Snapshot;

pub struct EngineHandle {
    inner: Option<Engine>,
    pub error: Option<String>,
    pub data_dir: PathBuf,
    pub download_root: PathBuf,
    pub alias: String,
}

impl EngineHandle {
    pub fn new(data_dir: PathBuf, download_root: PathBuf, alias: String) -> Self {
        let mut handle = Self {
            inner: None,
            error: None,
            data_dir,
            download_root,
            alias,
        };
        handle.reconnect();
        handle
    }

    /// (Re)create the engine from the stored configuration.
    pub fn reconnect(&mut self) {
        self.inner = None;
        self.error = None;
        let _ = std::fs::create_dir_all(&self.data_dir);
        let _ = std::fs::create_dir_all(&self.download_root);
        let cfg = EngineConfig {
            data_dir: self.data_dir.clone(),
            download_root: self.download_root.clone(),
            alias: Some(self.alias.clone()),
            discovery: true,
            listen_port: 0,
            allow_loopback_join: false,
            layout: "categories".into(),
            // The engine restores the user's persisted root on its own; the
            // desktop has no forced-root mode.
            root_override: None,
        };
        match catch_unwind(AssertUnwindSafe(|| Engine::new(cfg))) {
            Ok(Ok(engine)) => {
                self.inner = Some(engine);
            }
            Ok(Err(e)) => {
                self.error = Some(format!("Could not start the Liora engine: {e}"));
            }
            Err(_) => {
                self.error = Some("The Liora engine stopped unexpectedly while starting.".into());
            }
        }
    }

    pub fn is_running(&self) -> bool {
        self.inner.is_some()
    }

    /// Latest snapshot, parsed tolerantly. `None` while the engine is down or
    /// if the snapshot could not be read.
    pub fn snapshot(&self) -> Option<Snapshot> {
        let engine = self.inner.as_ref()?;
        let json = match catch_unwind(AssertUnwindSafe(|| engine.snapshot_json())) {
            Ok(j) => j,
            Err(_) => {
                // A panic inside the engine must never take the UI down.
                return None;
            }
        };
        serde_json::from_str::<Snapshot>(&json).ok()
    }

    /// Send one JSON command. Returns the parsed response on `{"ok":true}`.
    pub fn command(&self, cmd: Value) -> Result<Value, String> {
        let engine = self.inner.as_ref().ok_or_else(|| {
            self.error
                .clone()
                .unwrap_or_else(|| "Engine is not running.".into())
        })?;
        let payload = serde_json::to_string(&cmd).map_err(|e| format!("Invalid command: {e}"))?;
        let raw = match catch_unwind(AssertUnwindSafe(|| engine.command_json(&payload))) {
            Ok(r) => r,
            Err(_) => {
                return Err("The engine hit an internal error while handling that action.".into());
            }
        };
        let parsed: Value = serde_json::from_str(&raw)
            .map_err(|_| "The engine returned an unreadable response.".to_string())?;
        if parsed.get("ok").and_then(Value::as_bool) == Some(true) {
            Ok(parsed)
        } else {
            Err(parsed
                .get("error")
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty())
                .unwrap_or("The engine rejected that action.")
                .to_string())
        }
    }

    pub fn set_alias(&mut self, alias: &str) -> Result<(), String> {
        let alias = alias.trim();
        if alias.is_empty() {
            return Err("Alias cannot be empty.".into());
        }
        let alias: String = alias.chars().filter(|c| !c.is_control()).take(48).collect();
        self.command(json!({ "cmd": "set_alias", "alias": alias }))?;
        self.alias = alias;
        Ok(())
    }

    pub fn shutdown(&self) {
        if let Some(engine) = &self.inner {
            let _ = catch_unwind(AssertUnwindSafe(|| engine.shutdown()));
        }
    }
}

/// `%APPDATA%\Liora` (falling back to `%USERPROFILE%\.liora` or a local dir).
pub fn default_data_dir() -> PathBuf {
    if let Some(appdata) = std::env::var_os("APPDATA") {
        if !appdata.is_empty() {
            return PathBuf::from(appdata).join("Liora");
        }
    }
    if let Some(profile) = std::env::var_os("USERPROFILE") {
        if !profile.is_empty() {
            return PathBuf::from(profile).join(".liora");
        }
    }
    PathBuf::from(".liora")
}

/// `%USERPROFILE%\Downloads\Liora`.
pub fn default_download_root() -> PathBuf {
    if let Some(profile) = std::env::var_os("USERPROFILE") {
        if !profile.is_empty() {
            return PathBuf::from(profile).join("Downloads").join("Liora");
        }
    }
    if let Some(home) = std::env::var_os("HOME") {
        if !home.is_empty() {
            return PathBuf::from(home).join("Downloads").join("Liora");
        }
    }
    PathBuf::from("Downloads").join("Liora")
}

/// Computer name as the initial friendly alias.
pub fn default_alias() -> String {
    for key in ["COMPUTERNAME", "HOSTNAME"] {
        if let Ok(name) = std::env::var(key) {
            let name = name.trim();
            if !name.is_empty() {
                return name.chars().take(48).collect();
            }
        }
    }
    "Liora Device".into()
}

/// Open a folder in the OS file manager, or reveal a file in its parent.
pub fn open_in_file_manager(path: &Path, reveal: bool) {
    if path.as_os_str().is_empty() {
        return;
    }
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let mut cmd = std::process::Command::new("explorer.exe");
        if reveal && path.is_file() {
            cmd.arg(format!("/select,{}", path.display()));
        } else if path.is_file() {
            if let Some(parent) = path.parent() {
                cmd.arg(parent);
            }
        } else {
            cmd.arg(path);
        }
        let _ = cmd.creation_flags(CREATE_NO_WINDOW).spawn();
    }
    #[cfg(not(target_os = "windows"))]
    {
        let target = if path.is_file() {
            path.parent().unwrap_or(path)
        } else {
            path
        };
        let _ = std::process::Command::new("xdg-open").arg(target).spawn();
    }
}
