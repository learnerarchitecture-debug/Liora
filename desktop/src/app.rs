//! Application state, navigation rail, polling loop and command dispatch.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, Id, Layout, Margin, Order, Rect, RichText, Sense,
    Stroke, StrokeKind, TextureHandle, Ui, Vec2, vec2,
};
use serde_json::{Value, json};

use crate::engine::{self, EngineHandle};
use crate::model::Snapshot;
use crate::prefs;
use crate::screens;
use crate::theme::*;
use crate::ui::{self, Icon};
use crate::update;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Map a stored preference to a theme mode and resolve `System` against the OS.
fn resolve_theme_mode(ctx: &egui::Context, pref: prefs::ThemeMode) -> ThemeMode {
    let mode = match pref {
        prefs::ThemeMode::System => ThemeMode::System,
        prefs::ThemeMode::Light => ThemeMode::Light,
        prefs::ThemeMode::Dark => ThemeMode::Dark,
    };
    resolve_mode(ctx, mode)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screen {
    Home,
    Send,
    Receive,
    Radar,
    Trusted,
    Settings,
    Security,
}

impl Screen {
    pub fn title(self) -> &'static str {
        match self {
            Screen::Home => "Home",
            Screen::Send => "Send",
            Screen::Receive => "Receive",
            Screen::Radar => "Radar",
            Screen::Trusted => "Trusted",
            Screen::Settings => "Settings",
            Screen::Security => "Security",
        }
    }

    pub fn icon(self) -> Icon {
        match self {
            Screen::Home => Icon::Home,
            Screen::Send => Icon::Send,
            Screen::Receive => Icon::Receive,
            Screen::Radar => Icon::Radar,
            Screen::Trusted => Icon::Shield,
            Screen::Settings => Icon::Settings,
            Screen::Security => Icon::Shield,
        }
    }

    pub fn shortcut(self) -> &'static str {
        match self {
            Screen::Home => "Ctrl+1",
            Screen::Send => "Ctrl+2",
            Screen::Receive => "Ctrl+3",
            Screen::Radar => "Ctrl+4",
            Screen::Trusted => "Ctrl+6",
            Screen::Settings => "Ctrl+5",
            Screen::Security => "Ctrl+7",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToastKind {
    Info,
    Success,
    Error,
}

pub struct Toast {
    pub text: String,
    pub kind: ToastKind,
    pub until: Instant,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum View {
    Screen(Screen),
    Offer,
    Manifest,
    Progress,
    Result,
}

pub struct LioraApp {
    pub engine: EngineHandle,
    pub snap: Snapshot,
    pub screen: Screen,
    /// When a session is active, clicking a nav item temporarily shows that
    /// screen; the session stays one click away via the "Active session" item.
    pub session_detour: bool,
    pub alias_input: String,
    pub qr_send: String,
    pub code_send: String,
    pub qr_recv: String,
    pub code_recv: String,
    pub selected_paths: Vec<PathBuf>,
    pub toast: Option<Toast>,
    pub last_poll: Instant,
    pub offer_key: String,
    pub offer_deadline: Option<Instant>,
    pub offer_total_ms: u64,
    pub qr_cache: Option<(String, TextureHandle)>,
    pub confirm_accept: bool,
    pub focus_code: bool,
    pub last_phase: String,
    pub update: update::UpdateController,
    /// True once the single foreground-launch update check has been started.
    launch_update_checked: bool,
    /// Desktop UI preferences (auto-open folder, launch at login), persisted
    /// in the app data folder. All opt-in and off by default.
    pub prefs: prefs::UiPrefs,
    /// Current Windows capture-shield state (true while pairing material is
    /// visible on screen).
    capture_shield: bool,
    /// Resolved appearance theme (System follows the OS).
    theme_mode: ThemeMode,
    /// Selected UI language tag (English ships in v1.0).
    pub ui_language: String,
}

impl LioraApp {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        data_dir: PathBuf,
        download_root: PathBuf,
        alias: String,
    ) -> Self {
        // Load prefs early so the initial theme matches the stored preference.
        let engine = EngineHandle::new(data_dir, download_root, alias.clone());
        let prefs = prefs::UiPrefs::load(&engine.data_dir);
        let theme_mode = resolve_theme_mode(&cc.egui_ctx, prefs.theme());
        install(&cc.egui_ctx, theme_mode);
        let snap = engine.snapshot().unwrap_or_default();
        let alias_input = if snap.local_alias.trim().is_empty() {
            alias
        } else {
            snap.local_alias.clone()
        };
        let last_phase = snap.phase().to_string();
        Self {
            engine,
            snap,
            screen: Screen::Home,
            session_detour: false,
            alias_input,
            qr_send: String::new(),
            code_send: String::new(),
            qr_recv: String::new(),
            code_recv: String::new(),
            selected_paths: Vec::new(),
            toast: None,
            last_poll: Instant::now() - Duration::from_secs(1),
            offer_key: String::new(),
            offer_deadline: None,
            offer_total_ms: 30_000,
            qr_cache: None,
            confirm_accept: false,
            focus_code: false,
            last_phase,
            update: update::UpdateController::new(),
            launch_update_checked: false,
            ui_language: if prefs.language.trim().is_empty() {
                "en".to_string()
            } else {
                prefs.language.clone()
            },
            prefs,
            capture_shield: false,
            theme_mode,
        }
    }

    /// Persist the desktop UI preferences.
    pub fn save_prefs(&mut self) {
        self.prefs.save(&self.engine.data_dir);
    }

    /// Change the appearance theme, re-apply the egui style, and persist.
    pub fn set_theme_mode(&mut self, ctx: &egui::Context, mode: ThemeMode) {
        self.theme_mode = mode;
        self.prefs.theme_mode = match mode {
            ThemeMode::System => "system",
            ThemeMode::Light => "light",
            ThemeMode::Dark => "dark",
        }
        .to_string();
        self.save_prefs();
        let resolved = resolve_mode(ctx, mode);
        apply_style(ctx, resolved);
        ctx.request_repaint();
    }

    /// Opt in/out of starting Liora at sign-in, applying the OS entry and
    /// persisting the choice. Off by default.
    pub fn set_launch_at_login(&mut self, enabled: bool) {
        match prefs::apply_launch_at_login(enabled) {
            Ok(()) => {
                self.prefs.launch_at_login = enabled;
                self.save_prefs();
                self.toast(
                    ToastKind::Success,
                    if enabled {
                        "Liora will start when you sign in."
                    } else {
                        "Liora won't start automatically."
                    },
                );
            }
            Err(e) => {
                self.toast(
                    ToastKind::Error,
                    format!("Couldn't update launch-at-login: {e}"),
                );
            }
        }
    }

    /// Enable the OS capture shield while pairing QR/code material is visible
    /// (doc 05/10: blocking screenshots/recording of one-time secrets).
    fn update_capture_shield(&mut self, sensitive: bool) {
        if self.capture_shield == sensitive {
            return;
        }
        self.capture_shield = sensitive;
        set_capture_shield(sensitive);
    }

    // ---------------------------------------------------------------------
    // Polling + snapshot application
    // ---------------------------------------------------------------------

    fn poll(&mut self, ctx: &egui::Context) {
        self.update.poll();
        if self.last_poll.elapsed() >= Duration::from_millis(200) {
            self.last_poll = Instant::now();
            if self.engine.is_running() {
                if let Some(snap) = self.engine.snapshot() {
                    self.apply_snapshot(snap, ctx);
                }
            }
        }
        // Keep the poll cadence light when idle; slightly faster while a
        // countdown, scan or transfer is animating.
        let active = self.snap.is_offer()
            || self.snap.radar.scanning
            || self.update.is_busy()
            || matches!(
                self.snap.phase(),
                "transferring" | "preparing" | "connecting" | "paused"
            );
        ctx.request_repaint_after(Duration::from_millis(if active { 100 } else { 200 }));
    }

    fn apply_snapshot(&mut self, snap: Snapshot, ctx: &egui::Context) {
        let now = Instant::now();
        let old_phase = self.last_phase.clone();
        let new_phase = snap.phase().to_string();

        if old_phase != new_phase {
            if new_phase == "manifest_review" {
                self.confirm_accept = false;
            }
            if matches!(new_phase.as_str(), "idle" | "offer") {
                self.session_detour = false;
            }
            let auto_open = self.prefs.auto_open_folder
                && new_phase == "completed"
                && snap.local_role == "receiver";
            let run_command = !self.prefs.post_transfer_command.trim().is_empty()
                && new_phase == "completed";
            self.last_phase = new_phase;
            if auto_open || run_command {
                let root = if snap.download_root.trim().is_empty() {
                    self.engine.download_root.clone()
                } else {
                    PathBuf::from(&snap.download_root)
                };
                if auto_open {
                    let _ = std::fs::create_dir_all(&root);
                    engine::open_in_file_manager(&root, false);
                }
                if run_command {
                    self.run_post_transfer_command(&root);
                }
            }
        }

        if snap.local_alias.trim().is_empty() {
            // keep what the user typed
        } else if self.alias_input.trim().is_empty() {
            self.alias_input = snap.local_alias.clone();
        }

        // If the engine cleared the outgoing queue (dismiss/clear), drop our
        // local path mirror so the next pick doesn't resurrect old files.
        if self.snap.outgoing.is_empty() == false
            && snap.outgoing.is_empty()
            && self.snap.phase() != "offer"
        {
            self.selected_paths.clear();
        }

        // Offer countdown: resync when the offer changes or the engine's view
        // disagrees materially with our local deadline.
        if let Some(offer) = &snap.offer {
            let key = format!("{}|{}", offer.uri, offer.code);
            let engine_ms = offer.expires_in_ms;
            let local_ms = self
                .offer_deadline
                .map(|d| d.saturating_duration_since(now).as_millis() as u64);
            let needs_sync = key != self.offer_key
                || self.offer_deadline.is_none()
                || engine_ms == 0
                || local_ms
                    .map(|l| l.abs_diff(engine_ms) > 1_500)
                    .unwrap_or(true);
            if needs_sync {
                self.offer_key = key;
                self.offer_total_ms = engine_ms.max(1).min(60_000);
                self.offer_deadline = Some(now + Duration::from_millis(engine_ms));
            }
            if self
                .qr_cache
                .as_ref()
                .map(|(u, _)| u != &offer.uri)
                .unwrap_or(true)
            {
                if let Some(tex) = ui::make_qr_texture(ctx, &offer.uri) {
                    self.qr_cache = Some((offer.uri.clone(), tex));
                } else {
                    self.qr_cache = None;
                }
            }
        } else {
            self.offer_key.clear();
            self.offer_deadline = None;
            self.qr_cache = None;
        }

        self.snap = snap;
    }

    // ---------------------------------------------------------------------
    // Command helpers
    // ---------------------------------------------------------------------

    pub fn toast(&mut self, kind: ToastKind, text: impl Into<String>) {
        let secs = if kind == ToastKind::Error { 5 } else { 3 };
        self.toast = Some(Toast {
            text: text.into(),
            kind,
            until: Instant::now() + Duration::from_secs(secs),
        });
    }

    /// Send a command; on failure show an error toast. Returns true on success.
    pub fn cmd(&mut self, cmd: Value) -> bool {
        match self.engine.command(cmd) {
            Ok(_) => true,
            Err(e) => {
                self.toast(ToastKind::Error, e);
                false
            }
        }
    }

    pub fn cmd_with_toast(&mut self, cmd: Value, ok_msg: &str) -> bool {
        if self.cmd(cmd) {
            self.toast(ToastKind::Success, ok_msg);
            true
        } else {
            false
        }
    }

    pub fn go(&mut self, screen: Screen) {
        self.screen = screen;
        self.session_detour = true;
    }

    pub fn show_session(&mut self) {
        self.session_detour = false;
    }

    pub fn retry_engine(&mut self) {
        self.engine.reconnect();
        if self.engine.is_running() {
            self.toast(ToastKind::Success, "Engine started.");
            self.last_poll = Instant::now() - Duration::from_secs(1);
        } else {
            let msg = self
                .engine
                .error
                .clone()
                .unwrap_or_else(|| "Could not start the engine.".into());
            self.toast(ToastKind::Error, msg);
        }
    }

    // ---------------------------------------------------------------------
    // Outgoing selection
    // ---------------------------------------------------------------------

    pub fn choose_files(&mut self) {
        if let Some(files) = rfd::FileDialog::new()
            .set_title("Choose files to send")
            .pick_files()
        {
            self.add_files(files);
        }
    }

    /// Pick one folder to send. The engine walks it recursively, preserving the
    /// folder structure on the receiver (empty subfolders included; symlinks
    /// and special files are skipped).
    pub fn choose_folder(&mut self) {
        if let Some(folder) = rfd::FileDialog::new()
            .set_title("Choose a folder to send")
            .pick_folder()
        {
            self.add_files(vec![folder]);
        }
    }

    pub fn add_files(&mut self, paths: Vec<PathBuf>) {
        let mut all = self.selected_paths.clone();
        let before = all.len();
        for path in paths {
            if !all.contains(&path) {
                all.push(path);
            }
        }
        if all.len() == before {
            return;
        }
        self.selected_paths = all;
        self.screen = Screen::Send;
        self.session_detour = true;
        self.push_outgoing();
    }

    fn push_outgoing(&mut self) {
        let paths: Vec<String> = self
            .selected_paths
            .iter()
            .map(|p| p.to_string_lossy().into_owned())
            .collect();
        if paths.is_empty() {
            self.clear_outgoing();
            return;
        }
        if self.cmd(json!({ "cmd": "add_outgoing", "paths": paths })) {
            let n = self.selected_paths.len();
            self.toast(
                ToastKind::Info,
                format!("{n} item{} ready to send.", if n == 1 { "" } else { "s" }),
            );
        }
    }

    pub fn clear_outgoing(&mut self) {
        if self.cmd(json!({ "cmd": "clear_outgoing" })) {
            self.selected_paths.clear();
        }
    }

    pub fn remove_outgoing_at(&mut self, index: usize) {
        if index < self.selected_paths.len() {
            self.selected_paths.remove(index);
            self.push_outgoing();
        }
    }

    // ---------------------------------------------------------------------
    // Pairing / session commands
    // ---------------------------------------------------------------------

    pub fn create_offer(&mut self, role: &str) {
        if role == "sender" && self.snap.outgoing.is_empty() && self.selected_paths.is_empty() {
            self.toast(
                ToastKind::Error,
                "Choose at least one file or folder before creating a sender offer.",
            );
            return;
        }
        self.session_detour = false;
        self.offer_key.clear();
        self.offer_deadline = None;
        if self.cmd(json!({ "cmd": "start_offer", "role": role })) {
            self.last_poll = Instant::now() - Duration::from_secs(1);
        }
    }

    pub fn cancel_offer(&mut self) {
        if self.cmd(json!({ "cmd": "cancel_offer" })) {
            self.offer_key.clear();
            self.offer_deadline = None;
            self.qr_cache = None;
            self.toast(ToastKind::Info, "Offer cancelled.");
        }
    }

    pub fn join_qr(&mut self, raw: &str) {
        let uri = raw.trim();
        if uri.is_empty() {
            self.toast(
                ToastKind::Error,
                "Paste the liora:// link from the other device first.",
            );
            return;
        }
        if !uri.to_ascii_lowercase().starts_with("liora://") {
            self.toast(
                ToastKind::Error,
                "That doesn't look like a Liora QR link (expected liora://…).",
            );
            return;
        }
        self.session_detour = false;
        if self.cmd(json!({ "cmd": "join_qr", "uri": uri })) {
            self.toast(ToastKind::Info, "Joining…");
        }
    }

    pub fn join_code(&mut self, raw: &str, host_role: &str) {
        let Some(code) = ui::normalize_code_for_send(raw) else {
            self.toast(
                ToastKind::Error,
                "Enter the 8-character code shown on the other device (XXXX-XXXX).",
            );
            return;
        };
        self.session_detour = false;
        if self.cmd(json!({ "cmd": "join_code", "code": code, "host_role": host_role })) {
            self.toast(ToastKind::Info, "Joining…");
        }
    }

    pub fn accept_manifest(&mut self) {
        if self.cmd(json!({ "cmd": "accept_manifest" })) {
            self.confirm_accept = false;
        }
    }

    pub fn decline_manifest(&mut self) {
        self.confirm_accept = false;
        self.cmd(json!({ "cmd": "decline_manifest" }));
    }

    pub fn pause_transfer(&mut self) {
        self.cmd(json!({ "cmd": "pause_transfer" }));
    }

    pub fn resume_transfer(&mut self) {
        self.cmd(json!({ "cmd": "resume_transfer" }));
    }

    pub fn cancel_session(&mut self) {
        self.confirm_accept = false;
        if self.cmd(json!({ "cmd": "cancel_session" })) {
            self.toast(ToastKind::Info, "Cancelling…");
        }
    }

    pub fn dismiss_result(&mut self) {
        if self.cmd(json!({ "cmd": "dismiss_result" })) {
            self.session_detour = false;
            self.screen = Screen::Home;
            self.confirm_accept = false;
            self.selected_paths.clear();
        }
    }

    pub fn radar_scan(&mut self) {
        if self.cmd(json!({ "cmd": "radar_scan" })) {
            self.last_poll = Instant::now() - Duration::from_secs(1);
        }
    }

    pub fn save_alias(&mut self) {
        match self.engine.set_alias(&self.alias_input) {
            Ok(()) => {
                self.alias_input = self.engine.alias.clone();
                self.toast(ToastKind::Success, "Alias saved.");
                self.last_poll = Instant::now() - Duration::from_secs(1);
            }
            Err(e) => self.toast(ToastKind::Error, e),
        }
    }

    pub fn open_downloads(&self) {
        let root = if self.snap.download_root.trim().is_empty() {
            self.engine.download_root.clone()
        } else {
            PathBuf::from(&self.snap.download_root)
        };
        let _ = std::fs::create_dir_all(&root);
        engine::open_in_file_manager(&root, false);
    }

    // ---------------------------------------------------------------------
    // Trusted devices / trusted-only / trusted receive
    // ---------------------------------------------------------------------

    /// Explicit opt-in to trust the device from the last QR/CODE session.
    pub fn trust_peer(&mut self) {
        if self.cmd_with_toast(
            json!({ "cmd": "trust_peer" }),
            "Device added to your trusted list.",
        ) {
            self.last_poll = Instant::now() - Duration::from_secs(1);
        }
    }

    pub fn forget_peer(&mut self, id: &str) {
        if self.cmd_with_toast(json!({ "cmd": "forget_peer", "id": id }), "Device removed.") {
            self.last_poll = Instant::now() - Duration::from_secs(1);
        }
    }

    pub fn set_trusted_only(&mut self, enabled: bool) {
        if self.cmd(json!({ "cmd": "set_trusted_only", "enabled": enabled })) {
            self.toast(
                ToastKind::Info,
                if enabled {
                    "Trusted-only mode is on. New QR/code pairing is blocked."
                } else {
                    "Trusted-only mode is off."
                },
            );
            self.last_poll = Instant::now() - Duration::from_secs(1);
        }
    }

    pub fn arm_trusted_receive(&mut self) {
        if self.cmd(json!({ "cmd": "arm_trusted_receive" })) {
            self.toast(
                ToastKind::Success,
                "Trusted receive is armed for 5 minutes.",
            );
            self.last_poll = Instant::now() - Duration::from_secs(1);
        }
    }

    pub fn stop_trusted_receive(&mut self) {
        if self.cmd(json!({ "cmd": "stop_trusted_receive" })) {
            self.toast(ToastKind::Info, "Trusted receive stopped.");
            self.last_poll = Instant::now() - Duration::from_secs(1);
        }
    }

    /// Toggle "always receive from trusted devices" (persisted). When on, the
    /// trusted listener stays armed while the app is open and re-arms itself
    /// after sessions/network changes. Manifest approval still applies.
    pub fn set_trusted_receive_always(&mut self, enabled: bool) {
        if self.cmd(json!({ "cmd": "set_trusted_receive_always", "enabled": enabled })) {
            self.toast(
                ToastKind::Success,
                if enabled {
                    "Trusted receive is now always on."
                } else {
                    "Always-receive turned off."
                },
            );
            self.last_poll = Instant::now() - Duration::from_secs(1);
        }
    }

    /// Opt a trusted device in/out of automatic file acceptance (no per-transfer
    /// Approve tap). The manifest is still validated and the dangerous-content
    /// gate still runs. Default off.
    pub fn set_device_auto_accept(&mut self, device_id: &str, enabled: bool) {
        let msg = if enabled {
            "Auto-accept ON for this device — its files arrive without a tap."
        } else {
            "Auto-accept OFF for this device."
        };
        if self.cmd(json!({
            "cmd": "set_device_auto_accept",
            "device_id": device_id,
            "enabled": enabled
        })) {
            self.toast(ToastKind::Success, msg);
            self.last_poll = Instant::now() - Duration::from_secs(1);
        }
    }

    /// Run the user's opt-in post-transfer command once a transfer completes.
    /// It goes through the system shell on this PC and never blocks the UI
    /// (detached spawn); `LIORA_DOWNLOAD_ROOT` is exposed in its environment.
    /// Only commands the user trusts should be set — this is their own machine.
    fn run_post_transfer_command(&mut self, root: &std::path::Path) {
        let command = self.prefs.post_transfer_command.trim();
        if command.is_empty() {
            return;
        }
        let mut cmd = if cfg!(target_os = "windows") {
            let mut c = std::process::Command::new("cmd");
            c.args(["/C", command]);
            c
        } else {
            let mut c = std::process::Command::new("sh");
            c.args(["-c", command]);
            c
        };
        cmd.env("LIORA_DOWNLOAD_ROOT", root.display().to_string());
        match cmd.spawn() {
            Ok(_) => self.toast(ToastKind::Success, "Post-transfer command started."),
            Err(e) => self.toast(
                ToastKind::Error,
                format!("Couldn't start the post-transfer command: {e}"),
            ),
        }
    }

    /// Reconnect to a nearby device that is armed for trusted receive.
    pub fn join_trusted(&mut self, host: &str, port: u16) {
        self.session_detour = false;
        if self.cmd(json!({ "cmd": "join_trusted", "targets": [ { "host": host, "port": port } ] }))
        {
            self.toast(ToastKind::Info, "Connecting to trusted device…");
            self.last_poll = Instant::now() - Duration::from_secs(1);
        }
    }

    pub fn reset_identity(&mut self) {
        if self.cmd_with_toast(
            json!({ "cmd": "reset_identity" }),
            "This device's identity was reset. Re-pair devices you trust.",
        ) {
            self.selected_paths.clear();
            self.last_poll = Instant::now() - Duration::from_secs(1);
        }
    }

    pub fn disconnect_all(&mut self) {
        if self.cmd(json!({ "cmd": "disconnect_all" })) {
            self.toast(ToastKind::Info, "All connections were disconnected.");
            self.session_detour = false;
            self.screen = Screen::Home;
            self.selected_paths.clear();
            self.last_poll = Instant::now() - Duration::from_secs(1);
        }
    }

    // ---------------------------------------------------------------------
    // Storage
    // ---------------------------------------------------------------------

    pub fn set_storage_layout(&mut self, layout: &str, root: Option<&str>) {
        let mut cmd = json!({ "cmd": "set_storage", "layout": layout });
        if let Some(r) = root {
            cmd["root"] = json!(r);
        }
        if self.cmd(cmd) {
            self.toast(ToastKind::Success, "Storage settings updated.");
            self.last_poll = Instant::now() - Duration::from_secs(1);
        }
    }

    /// Cap (or clear) the sender bandwidth. `bytes_per_sec == 0` clears it.
    /// Applied live to an active transfer and persisted across restarts.
    pub fn set_bandwidth_limit(&mut self, bytes_per_sec: u64) {
        let ok_msg = if bytes_per_sec == 0 {
            "Bandwidth limit cleared."
        } else {
            "Transfer speed capped."
        };
        let ok = self.cmd_with_toast(
            json!({ "cmd": "set_bandwidth_limit", "bytes_per_sec": bytes_per_sec }),
            ok_msg,
        );
        if ok {
            self.last_poll = Instant::now() - Duration::from_secs(1);
        }
    }

    /// Pick a single-folder root via the native folder dialog.
    pub fn choose_storage_root(&mut self) {
        if let Some(folder) = rfd::FileDialog::new()
            .set_title("Choose where received files are saved")
            .pick_folder()
        {
            let layout = if self.snap.storage_layout == "single_folder" {
                "single_folder"
            } else {
                "categories"
            };
            self.set_storage_layout(layout, Some(&folder.to_string_lossy()));
        }
    }

    // ---------------------------------------------------------------------
    // Derived state
    // ---------------------------------------------------------------------

    pub fn offer_remaining_ms(&self) -> u64 {
        if self.snap.offer_locked {
            return 0;
        }
        match self.offer_deadline {
            Some(deadline) => deadline
                .saturating_duration_since(Instant::now())
                .as_millis() as u64,
            None => self
                .snap
                .offer
                .as_ref()
                .map(|o| o.expires_in_ms)
                .unwrap_or(0),
        }
    }

    pub fn offer_fraction(&self) -> f32 {
        if self.offer_total_ms == 0 {
            return 0.0;
        }
        (self.offer_remaining_ms() as f32 / self.offer_total_ms as f32).clamp(0.0, 1.0)
    }

    pub fn current_view(&self) -> View {
        if self.snap.has_session_view() && !self.session_detour {
            match self.snap.phase() {
                "offer" => View::Offer,
                "manifest_review" if self.snap.manifest.is_some() => View::Manifest,
                "connecting" | "selecting" | "awaiting_manifest" | "manifest_review"
                | "waiting_accept" | "preparing" | "transferring" | "paused" | "reconnecting" => {
                    View::Progress
                }
                "completed" | "declined" | "cancelled" | "failed" => View::Result,
                _ => View::Screen(self.screen),
            }
        } else {
            View::Screen(self.screen)
        }
    }

    pub fn view_label(&self) -> &'static str {
        match self.current_view() {
            View::Screen(s) => s.title(),
            View::Offer => "Pairing",
            View::Manifest => "Review files",
            View::Progress => "Transfer",
            View::Result => "Result",
        }
    }

    // ---------------------------------------------------------------------
    // Frame hooks
    // ---------------------------------------------------------------------

    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        let ctrl = ctx.input(|i| i.modifiers.ctrl && !i.modifiers.alt);
        if ctrl {
            let target = ctx.input(|i| {
                if i.key_pressed(egui::Key::Num1) {
                    Some(Screen::Home)
                } else if i.key_pressed(egui::Key::Num2) {
                    Some(Screen::Send)
                } else if i.key_pressed(egui::Key::Num3) {
                    Some(Screen::Receive)
                } else if i.key_pressed(egui::Key::Num4) {
                    Some(Screen::Radar)
                } else if i.key_pressed(egui::Key::Num6) {
                    Some(Screen::Trusted)
                } else {
                    None
                }
            });
            if let Some(s) = target {
                self.go(s);
            }
            if ctx.input(|i| i.key_pressed(egui::Key::Num5)) {
                self.go(Screen::Settings);
            }
            if ctx.input(|i| i.key_pressed(egui::Key::Num7)) {
                self.go(Screen::Security);
            }
            if ctx.input(|i| i.key_pressed(egui::Key::O)) {
                self.choose_files();
            }
        }
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            if self.confirm_accept {
                self.confirm_accept = false;
            } else if self.snap.has_session_view() && self.session_detour {
                self.session_detour = false;
            }
        }
    }

    // ---------------------------------------------------------------------
    // Nav rail
    // ---------------------------------------------------------------------

    fn nav_ui(&mut self, ui: &mut Ui) {
        // Wordmark
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(vec2(42.0, 42.0), Sense::hover());
            ui::paint_mark(ui.painter(), rect, true);
            ui.add_space(2.0);
            ui.vertical(|ui| {
                ui.add_space(1.0);
                ui.label(RichText::new("Liora").font(heading(27.0)).color(TEXT));
                ui.label(
                    RichText::new("Yours alone. Nearby.")
                        .font(body(11.5))
                        .color(TEXT_SECONDARY),
                );
            });
        });
        ui.add_space(10.0);
        ui::beam_line(ui, 3.0);
        ui.add_space(12.0);

        let view = self.current_view();
        let session_active = self.snap.has_session_view();
        if session_active {
            let selected = !self.session_detour && view != View::Screen(self.screen);
            if nav_item(
                ui,
                Icon::Shield,
                "Active session",
                selected,
                Some("Return to the current session"),
            ) {
                self.show_session();
            }
            ui.add_space(4.0);
        }

        for screen in [
            Screen::Home,
            Screen::Send,
            Screen::Receive,
            Screen::Radar,
            Screen::Trusted,
            Screen::Settings,
        ] {
            let selected = match view {
                View::Screen(s) => s == screen,
                _ => false,
            };
            let hint = format!("{} ({})", screen.title(), screen.shortcut());
            if nav_item(ui, screen.icon(), screen.title(), selected, Some(&hint)) {
                self.go(screen);
            }
        }

        ui.add_space(8.0);

        // Security Center is pinned above the protection footer (doc 03 §2.1).
        {
            let selected = matches!(view, View::Screen(Screen::Security));
            if nav_item(
                ui,
                Icon::Shield,
                "Security Center",
                selected,
                Some(&format!(
                    "Security Center ({})",
                    Screen::Security.shortcut()
                )),
            ) {
                self.go(Screen::Security);
            }
        }

        ui.add_space(8.0);

        // Footer fills the remaining height, anchored to the bottom.
        ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
            ui.label(
                RichText::new(format!("Liora for Windows · v{VERSION}"))
                    .font(body(11.5))
                    .color(TEXT_DIM),
            );
            ui.add_space(2.0);
            ui.label(
                RichText::new("No account · No cloud · No tracking")
                    .font(body(11.0))
                    .color(TEXT_DIM),
            );
            ui.add_space(10.0);
            egui::Frame::NONE
                .fill(SURFACE)
                .stroke(Stroke::new(1.0, BORDER_SOFT))
                .corner_radius(CornerRadius::same(14))
                .inner_margin(Margin::same(12))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    let (label, color) = if !self.engine.is_running() {
                        ("Engine offline", ROSE)
                    } else if self.snap.discoverable {
                        ("Discoverable on LAN", ION)
                    } else {
                        ("Not discoverable", TEXT_SECONDARY)
                    };
                    ui::status_dot(ui, label, color);
                    ui.add_space(2.0);
                    let alias = if self.snap.local_alias.trim().is_empty() {
                        self.alias_input.as_str()
                    } else {
                        self.snap.local_alias.as_str()
                    };
                    ui.add(
                        egui::Label::new(
                            RichText::new(ui::short_text(alias, 22))
                                .font(strong(13.5))
                                .color(TEXT),
                        )
                        .truncate(),
                    );
                    ui.label(
                        RichText::new(self.snap.local_role_label())
                            .font(body(11.5))
                            .color(TEXT_SECONDARY),
                    );
                });
            ui.add_space(6.0);
        });
    }

    // ---------------------------------------------------------------------
    // Main content
    // ---------------------------------------------------------------------

    fn content_ui(&mut self, ui: &mut Ui) {
        // Compact top strip: where am I + live status.
        ui.horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
            ui::paint_icon(ui.painter(), Icon::Shield, rect, TEXT_SECONDARY);
            ui.label(
                RichText::new(format!("LIORA  /  {}", self.view_label().to_uppercase()))
                    .font(strong(12.0))
                    .color(TEXT_SECONDARY),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if self.snap.discoverable && self.engine.is_running() {
                    ui::icon_badge(ui, Icon::Radar, "Visible on LAN", ION);
                } else {
                    ui::icon_badge(ui, Icon::Shield, "Private", TEXT_SECONDARY);
                }
                ui.add_space(4.0);
                let alias = if self.snap.local_alias.trim().is_empty() {
                    self.alias_input.as_str()
                } else {
                    self.snap.local_alias.as_str()
                };
                ui.label(
                    RichText::new(format!("You: {}", ui::short_text(alias, 24)))
                        .font(body(12.5))
                        .color(TEXT_SECONDARY),
                );
            });
        });
        ui.add_space(10.0);

        if let Some(err) = self.engine.error.clone() {
            ui::banner(ui, ui::BannerKind::Danger, "Engine unavailable", &err);
            ui.add_space(8.0);
            if ui::button(ui, "Retry engine", ui::ButtonKind::Secondary) {
                self.retry_engine();
            }
            ui.add_space(12.0);
        }

        if let Some(err) = self.snap.error.clone() {
            if !err.trim().is_empty() {
                let can_dismiss = !self.snap.is_active_session() && !self.snap.is_offer();
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui::banner(ui, ui::BannerKind::Warning, "Engine message", &err);
                    });
                    if can_dismiss {
                        ui.add_space(6.0);
                        if ui::button(ui, "Dismiss", ui::ButtonKind::Ghost) {
                            self.cmd(json!({ "cmd": "dismiss_result" }));
                        }
                    }
                });
                ui.add_space(10.0);
            }
        }

        // In-session reconnect / resume state (doc 06 §10).
        if self.snap.reconnecting {
            let secs = self.snap.reconnect_deadline_ms / 1000;
            ui::banner(
                ui,
                ui::BannerKind::Warning,
                "Reconnecting…",
                &format!(
                    "The connection dropped. Trying to resume — {}s left before partial files are removed.",
                    secs
                ),
            );
            ui.add_space(10.0);
        } else if self.snap.reconnect_restored && self.snap.is_active_session() {
            ui::banner(
                ui,
                ui::BannerKind::Success,
                "Connection restored",
                if self.snap.phase() == "paused" {
                    "Paused — connection restored. Resume to continue."
                } else {
                    "The transfer resumed where it left off."
                },
            );
            ui.add_space(10.0);
        }

        match self.current_view() {
            View::Screen(screen) => match screen {
                Screen::Home => screens::home::ui(self, ui),
                Screen::Send => screens::send::ui(self, ui),
                Screen::Receive => screens::receive::ui(self, ui),
                Screen::Radar => screens::radar::ui(self, ui),
                Screen::Trusted => screens::trusted::ui(self, ui),
                Screen::Settings => screens::settings::ui(self, ui),
                Screen::Security => screens::security::ui(self, ui),
            },
            View::Offer => screens::session::offer_ui(self, ui),
            View::Manifest => screens::session::manifest_ui(self, ui),
            View::Progress => screens::session::progress_ui(self, ui),
            View::Result => screens::session::result_ui(self, ui),
        }
    }

    fn toast_ui(&mut self, ctx: &egui::Context) {
        let Some(toast) = &self.toast else { return };
        if Instant::now() >= toast.until {
            self.toast = None;
            return;
        }
        let (color, icon, label) = match toast.kind {
            ToastKind::Info => (SKY, Icon::Shield, "Info"),
            ToastKind::Success => (ION, Icon::Check, "Done"),
            ToastKind::Error => (ROSE, Icon::Warning, "Error"),
        };
        let text = toast.text.clone();
        egui::Area::new(Id::new("liora-toast"))
            .order(Order::Foreground)
            .anchor(Align2::CENTER_BOTTOM, [0.0, -22.0])
            .interactable(false)
            .show(ctx, |ui| {
                egui::Frame::NONE
                    .fill(SURFACE_RAISED)
                    .stroke(Stroke::new(1.0, ui::tint(color, 150)))
                    .corner_radius(CornerRadius::same(14))
                    .inner_margin(Margin::symmetric(16, 10))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let (rect, _) =
                                ui.allocate_exact_size(vec2(18.0, 18.0), Sense::hover());
                            ui::paint_icon(ui.painter(), icon, rect, color);
                            ui.label(RichText::new(label).font(strong(13.0)).color(color));
                            ui.add(
                                egui::Label::new(
                                    RichText::new(ui::short_text(&text, 140))
                                        .font(body(13.5))
                                        .color(TEXT),
                                )
                                .wrap(),
                            );
                        });
                    });
            });
        ctx.request_repaint_after(Duration::from_millis(150));
    }

    fn drop_overlay(&self, ctx: &egui::Context) {
        if ctx.input(|i| i.raw.hovered_files.is_empty()) {
            return;
        }
        let rect = ctx.content_rect();
        let painter = ctx.layer_painter(egui::LayerId::new(
            Order::Foreground,
            Id::new("liora-drop-bg"),
        ));
        painter.rect_filled(rect, 0.0, Color32::from_rgba_unmultiplied(7, 10, 20, 190));
        painter.rect_stroke(
            rect.shrink(18.0),
            CornerRadius::same(22),
            Stroke::new(2.0, IRIS_HOVER),
            StrokeKind::Inside,
        );
        egui::Area::new(Id::new("liora-drop"))
            .order(Order::Foreground)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .interactable(false)
            .show(ctx, |ui| {
                egui::Frame::NONE
                    .fill(SURFACE)
                    .stroke(Stroke::new(1.0, BORDER))
                    .corner_radius(CornerRadius::same(22))
                    .inner_margin(Margin::same(28))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let (r, _) = ui.allocate_exact_size(vec2(46.0, 46.0), Sense::hover());
                            ui::paint_mark(ui.painter(), r, true);
                            ui.add_space(6.0);
                            ui.vertical(|ui| {
                                ui.label(
                                    RichText::new("Drop to send")
                                        .font(heading(24.0))
                                        .color(TEXT),
                                );
                                ui.label(
                                    RichText::new("Release to queue these files in Liora.")
                                        .font(body(13.5))
                                        .color(TEXT_SECONDARY),
                                );
                            });
                        });
                    });
            });
    }
}

impl eframe::App for LioraApp {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if !self.launch_update_checked {
            self.launch_update_checked = true;
            // Foreground-only launch check: a newer release shows the Home
            // "Update available" card; failures stay silent.
            self.update.check_silent(ctx, VERSION);
        }
        self.poll(ctx);
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .map(|f| f.path().to_path_buf())
                .collect()
        });
        if !dropped.is_empty() {
            self.add_files(dropped);
        }
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let sensitive = self.snap.is_offer() || matches!(self.current_view(), View::Offer);
        self.update_capture_shield(sensitive);
        self.handle_shortcuts(&ctx);

        egui::Panel::left("liora-nav")
            .exact_size(224.0)
            .resizable(false)
            .frame(
                egui::Frame::NONE
                    .fill(CANVAS)
                    .inner_margin(Margin::symmetric(16, 16)),
            )
            .show(ui, |ui| {
                self.nav_ui(ui);
            });

        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(BG).inner_margin(Margin {
                left: 30,
                right: 30,
                top: 16,
                bottom: 14,
            }))
            .show(ui, |ui| {
                self.content_ui(ui);
            });

        self.toast_ui(&ctx);
        self.drop_overlay(&ctx);
    }

    fn on_exit(&mut self) {
        self.engine.shutdown();
    }

    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        let c = BG;
        [
            c.r() as f32 / 255.0,
            c.g() as f32 / 255.0,
            c.b() as f32 / 255.0,
            1.0,
        ]
    }
}

/// Exclude the Liora window from screen capture while one-time pairing
/// material (QR/code) is visible. No-op on non-Windows targets.
#[cfg(target_os = "windows")]
fn set_capture_shield(exclude: bool) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{FindWindowW, SetWindowDisplayAffinity};
    // WDA_EXCLUDEFROMCAPTURE (Windows 10 2004+); WDA_NONE re-enables capture.
    const WDA_EXCLUDEFROMCAPTURE: u32 = 0x0000_0011;
    const WDA_NONE: u32 = 0;
    let title: Vec<u16> = "Liora\0".encode_utf16().collect();
    unsafe {
        let hwnd = FindWindowW(std::ptr::null(), title.as_ptr());
        if !hwnd.is_null() {
            let affinity = if exclude {
                WDA_EXCLUDEFROMCAPTURE
            } else {
                WDA_NONE
            };
            let _ = SetWindowDisplayAffinity(hwnd, affinity);
        }
    }
}

#[cfg(not(target_os = "windows"))]
fn set_capture_shield(_exclude: bool) {}

/// One rail item: painted icon + label, full-row click target, hover + selected
/// states with a beam indicator. Keyboard users can jump via Ctrl+1..5.
fn nav_item(ui: &mut Ui, icon: Icon, label: &str, selected: bool, tooltip: Option<&str>) -> bool {
    let width = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 44.0), Sense::click());
    let hovered = resp.hovered();
    let radius = CornerRadius::same(12);

    if selected {
        ui.painter().rect_filled(rect, radius, SURFACE);
        ui.painter().rect_stroke(
            rect,
            radius,
            Stroke::new(1.0, BORDER_SOFT),
            StrokeKind::Inside,
        );
        let bar = Rect::from_min_size(rect.min + vec2(0.0, 9.0), vec2(3.0, 26.0));
        ui::paint_beam_round_rect(ui.painter(), bar, 1.5);
    } else if hovered {
        ui.painter()
            .rect_filled(rect, radius, ui::tint(SURFACE, 170));
    }

    let fg = if selected {
        TEXT
    } else if hovered {
        TEXT
    } else {
        TEXT_SECONDARY
    };
    let icon_rect = Rect::from_center_size(rect.left_center() + vec2(26.0, 0.0), vec2(18.0, 18.0));
    let icon_color = if selected { IRIS_HOVER } else { fg };
    ui::paint_icon(ui.painter(), icon, icon_rect, icon_color);
    ui.painter().text(
        rect.left_center() + vec2(48.0, 0.0),
        Align2::LEFT_CENTER,
        label,
        if selected { strong(14.5) } else { body(14.5) },
        fg,
    );

    if hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let resp = if let Some(tip) = tooltip {
        resp.on_hover_text(tip)
    } else {
        resp
    };
    resp.clicked()
}
