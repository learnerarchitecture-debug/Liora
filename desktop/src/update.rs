//! Update checks against the project's public GitHub Releases.
//!
//! Liora makes one foreground check when it opens (and again only when the
//! user explicitly presses "Check for updates"); a newer release shows an
//! "Update available" card on Home. A check sends one plain HTTPS GET for
//! `repos/learnerarchitecture-debug/Liora/releases/latest` with a
//! `Liora/<version>` User-Agent (required by the GitHub API); there are no
//! identifiers, cookies, accounts, background timers or telemetry. Nothing is
//! downloaded until the user presses "Download & install".
//!
//! Update integrity is fail-closed: GitHub publishes a `sha256:` digest for
//! every release asset, and the installer is only written to disk (and only
//! offered for launch) after its SHA-256 matches that digest. A release asset
//! without a usable digest is never downloaded automatically.

use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::thread;
use std::time::{Duration, Instant};

use eframe::egui;
use serde_json::Value;
use sha2::{Digest, Sha256};

pub const RELEASES_PAGE: &str = "https://github.com/learnerarchitecture-debug/Liora/releases";
const LATEST_RELEASE_API: &str =
    "https://api.github.com/repos/learnerarchitecture-debug/Liora/releases/latest";
const MAX_API_BYTES: usize = 512 * 1024;
const MAX_DOWNLOAD_BYTES: usize = 512 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReleaseAsset {
    pub name: String,
    pub url: String,
    pub size: u64,
    /// Raw GitHub `digest` field (e.g. `sha256:<hex>`), when published.
    pub digest: Option<String>,
}

impl ReleaseAsset {
    /// The lowercase hex SHA-256 digest GitHub publishes for this asset, or
    /// `None` when the field is missing or malformed. Downloads are refused
    /// unless this is `Some` (fail-closed update integrity).
    pub fn digest_hex(&self) -> Option<String> {
        self.digest.as_deref().and_then(parse_sha256_digest)
    }
}

/// Parse GitHub's `digest` field (`sha256:<64 hex chars>`) into a normalized
/// lowercase hex string. Returns `None` for anything else (other algorithms,
/// wrong length, non-hex characters), so callers can fail closed.
pub fn parse_sha256_digest(raw: &str) -> Option<String> {
    let (algorithm, hex) = raw.split_once(':')?;
    if !algorithm.eq_ignore_ascii_case("sha256") {
        return None;
    }
    let hex = hex.trim();
    if hex.len() != 64 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    Some(hex.to_ascii_lowercase())
}

/// Hex SHA-256 of `bytes`, used to verify downloaded release assets.
pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    let mut out = String::with_capacity(64);
    for byte in hasher.finalize() {
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReleaseInfo {
    pub tag: String,
    pub version: String,
    pub name: String,
    pub html_url: String,
    pub notes: String,
    pub assets: Vec<ReleaseAsset>,
}

impl ReleaseInfo {
    /// Pick the installer asset for the platform this binary runs on.
    ///
    /// Windows selects the `.exe` installer (see [`ReleaseInfo::windows_asset`]).
    /// Other platforms currently have no in-app installer flow (Linux packages
    /// are published for manual download), so this returns `None` and the UI
    /// falls back to the release page.
    pub fn platform_asset(&self) -> Option<&ReleaseAsset> {
        #[cfg(target_os = "windows")]
        {
            self.windows_asset()
        }
        #[cfg(not(target_os = "windows"))]
        {
            None
        }
    }

    /// Pick the Windows installer asset attached to the release. Prefers a file
    /// named like `Liora-Setup-<version>[-x64].exe`; falls back to any `.exe`.
    pub fn windows_asset(&self) -> Option<&ReleaseAsset> {
        let mut best: Option<(&ReleaseAsset, i32)> = None;
        for asset in &self.assets {
            let lower = asset.name.to_ascii_lowercase();
            if !lower.ends_with(".exe") {
                continue;
            }
            let mut score = 0;
            if lower.contains("setup") {
                score += 4;
            }
            if lower.contains("liora") {
                score += 2;
            }
            let version_needle = self.version.to_ascii_lowercase();
            if !version_needle.is_empty() && lower.contains(&version_needle) {
                score += 2;
            }
            if lower.contains("x64") || lower.contains("amd64") {
                score += 1;
            }
            if best.map(|(_, s)| score > s).unwrap_or(true) {
                best = Some((asset, score));
            }
        }
        best.map(|(asset, _)| asset)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UpdateOutcome {
    UpToDate { latest: String },
    NoReleases,
    Available(ReleaseInfo),
}

enum UpdateEvent {
    Status(UpdateStatus),
    Progress { received: u64, total: Option<u64> },
}

#[derive(Clone, Debug)]
pub enum UpdateStatus {
    Idle,
    Checking,
    UpToDate {
        latest: String,
    },
    NoReleases,
    Available {
        release: ReleaseInfo,
        asset: Option<ReleaseAsset>,
    },
    Downloading {
        release: ReleaseInfo,
        asset: ReleaseAsset,
        received: u64,
        total: Option<u64>,
    },
    Downloaded {
        release: ReleaseInfo,
        path: PathBuf,
        launched: bool,
    },
    Failed {
        message: String,
    },
}

/// Owns the update state shown on Home and in Settings plus the worker channel.
pub struct UpdateController {
    pub status: UpdateStatus,
    rx: Option<Receiver<UpdateEvent>>,
    /// True while a silent foreground-launch check is running; its failure is
    /// swallowed back to `Idle` instead of surfacing an error.
    silent_failure: bool,
    /// Version the user dismissed from the Home "Update available" card.
    dismissed_version: Option<String>,
}

impl Default for UpdateController {
    fn default() -> Self {
        Self::new()
    }
}

impl UpdateController {
    pub fn new() -> Self {
        Self {
            status: UpdateStatus::Idle,
            rx: None,
            silent_failure: false,
            dismissed_version: None,
        }
    }

    /// True when the user hid the Home card for this release version.
    pub fn is_dismissed(&self, version: &str) -> bool {
        self.dismissed_version.as_deref() == Some(version)
    }

    /// Hide the Home "Update available" card for this release version.
    pub fn dismiss_home(&mut self, version: &str) {
        self.dismissed_version = Some(version.to_string());
    }

    pub fn is_busy(&self) -> bool {
        matches!(
            self.status,
            UpdateStatus::Checking | UpdateStatus::Downloading { .. }
        )
    }

    /// Drain worker events and launch a freshly downloaded installer.
    pub fn poll(&mut self) {
        let mut events = Vec::new();
        let mut disconnected = false;
        if let Some(rx) = &self.rx {
            loop {
                match rx.try_recv() {
                    Ok(event) => events.push(event),
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => {
                        disconnected = true;
                        break;
                    }
                }
            }
        }
        if disconnected {
            self.rx = None;
        }
        for event in events {
            match event {
                UpdateEvent::Progress { received, total } => {
                    if let UpdateStatus::Downloading {
                        received: current,
                        total: current_total,
                        ..
                    } = &mut self.status
                    {
                        *current = received;
                        if total.is_some() {
                            *current_total = total;
                        }
                    }
                }
                UpdateEvent::Status(status) => {
                    let status =
                        if self.silent_failure && matches!(status, UpdateStatus::Failed { .. }) {
                            self.silent_failure = false;
                            UpdateStatus::Idle
                        } else {
                            self.silent_failure = false;
                            status
                        };
                    if let UpdateStatus::Downloaded { release, path, .. } = status {
                        match launch_installer(&path) {
                            Ok(()) => {
                                self.status = UpdateStatus::Downloaded {
                                    release,
                                    path,
                                    launched: true,
                                };
                            }
                            Err(err) => {
                                self.status = UpdateStatus::Failed {
                                    message: format!(
                                        "Downloaded the installer to {} but couldn't start it: {err}",
                                        path.display()
                                    ),
                                };
                            }
                        }
                    } else {
                        self.status = status;
                    }
                }
            }
        }
    }

    /// Explicitly ask GitHub for the latest release. Runs on a worker thread.
    pub fn check(&mut self, ctx: &egui::Context, current_version: &str) {
        self.silent_failure = false;
        self.start_check(ctx, current_version);
    }

    /// One silent foreground-launch check: a newer release surfaces the Home
    /// "Update available" card, while any failure stays invisible (Idle).
    pub fn check_silent(&mut self, ctx: &egui::Context, current_version: &str) {
        if self.is_busy() {
            return;
        }
        self.silent_failure = true;
        self.start_check(ctx, current_version);
    }

    fn start_check(&mut self, ctx: &egui::Context, current_version: &str) {
        if self.is_busy() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        self.status = UpdateStatus::Checking;
        let worker_ctx = ctx.clone();
        let current = current_version.to_string();
        thread::spawn(move || {
            let next = match check_for_update(&current) {
                Ok(UpdateOutcome::NoReleases) => UpdateStatus::NoReleases,
                Ok(UpdateOutcome::UpToDate { latest }) => UpdateStatus::UpToDate { latest },
                Ok(UpdateOutcome::Available(release)) => {
                    let asset = release.platform_asset().cloned();
                    UpdateStatus::Available { release, asset }
                }
                Err(message) => UpdateStatus::Failed { message },
            };
            let _ = tx.send(UpdateEvent::Status(next));
            worker_ctx.request_repaint();
        });
        ctx.request_repaint();
    }

    /// Download the attached Windows installer, then launch it.
    pub fn download_and_install(&mut self, ctx: &egui::Context, current_version: &str) {
        if self.is_busy() {
            return;
        }
        let UpdateStatus::Available { release, asset } = self.status.clone() else {
            return;
        };
        let Some(asset) = asset else {
            return;
        };
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        self.status = UpdateStatus::Downloading {
            release: release.clone(),
            asset: asset.clone(),
            received: 0,
            total: (asset.size > 0).then_some(asset.size),
        };
        let worker_ctx = ctx.clone();
        let current = current_version.to_string();
        thread::spawn(move || {
            let sender = ProgressSender::new(tx.clone(), worker_ctx.clone());
            let result = download_installer(&asset, &current, |received, total| {
                sender.send(received, total);
            });
            let next = match result {
                Ok(path) => UpdateStatus::Downloaded {
                    release,
                    path,
                    launched: false,
                },
                Err(message) => UpdateStatus::Failed { message },
            };
            let _ = tx.send(UpdateEvent::Status(next));
            worker_ctx.request_repaint();
        });
        ctx.request_repaint();
    }

    /// Open the public releases page in the system browser.
    pub fn open_releases_page(&self) {
        open_url(RELEASES_PAGE);
    }

    pub fn open_url(&self, url: &str) {
        open_url(url);
    }
}

struct ProgressSender {
    tx: Sender<UpdateEvent>,
    ctx: egui::Context,
    last: Instant,
}

impl ProgressSender {
    fn new(tx: Sender<UpdateEvent>, ctx: egui::Context) -> Self {
        Self {
            tx,
            ctx,
            last: Instant::now() - Duration::from_secs(1),
        }
    }

    fn send(&self, received: u64, total: Option<u64>) {
        let finished = total.map(|t| received >= t).unwrap_or(false);
        if finished || self.last.elapsed() >= Duration::from_millis(150) {
            let _ = self.tx.send(UpdateEvent::Progress { received, total });
            self.ctx.request_repaint();
        }
    }
}

/// Check the latest GitHub release against the running version.
pub fn check_for_update(current_version: &str) -> Result<UpdateOutcome, String> {
    let user_agent = format!("Liora/{current_version}");
    let response = https_get::<fn(u64, Option<u64>)>(
        LATEST_RELEASE_API,
        &user_agent,
        Some("application/vnd.github+json"),
        MAX_API_BYTES,
        Duration::from_secs(15),
        None,
    )?;
    if response.status == 404 {
        // The repository has no published releases yet.
        return Ok(UpdateOutcome::NoReleases);
    }
    if response.status != 200 {
        let body = String::from_utf8_lossy(&response.body);
        let api_message = serde_json::from_str::<Value>(&body)
            .ok()
            .and_then(|v| v.get("message").and_then(Value::as_str).map(str::to_string));
        if response.status == 403 || response.status == 429 {
            if api_message
                .as_deref()
                .map(|m| m.to_ascii_lowercase().contains("rate limit"))
                .unwrap_or(false)
            {
                return Err("GitHub's rate limit was reached. Try again in a little while.".into());
            }
        }
        return Err(match api_message {
            Some(message) if !message.trim().is_empty() => {
                format!(
                    "GitHub returned HTTP {}: {}",
                    response.status,
                    message.trim()
                )
            }
            _ => format!("GitHub returned HTTP {}.", response.status),
        });
    }
    let text = std::str::from_utf8(&response.body)
        .map_err(|_| "GitHub returned a response that wasn't valid UTF-8.".to_string())?;
    let release = parse_release(text)?;
    if is_newer_version(&release.tag, current_version) {
        Ok(UpdateOutcome::Available(release))
    } else {
        Ok(UpdateOutcome::UpToDate {
            latest: release.version,
        })
    }
}

/// Parse the subset of the GitHub release JSON that Liora displays.
pub fn parse_release(json: &str) -> Result<ReleaseInfo, String> {
    let value: Value = serde_json::from_str(json)
        .map_err(|_| "GitHub returned an unexpected response.".to_string())?;
    let obj = value
        .as_object()
        .ok_or_else(|| "GitHub returned an unexpected response.".to_string())?;
    let tag = obj
        .get("tag_name")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "The GitHub release is missing a version tag.".to_string())?
        .to_string();
    let version = tag.trim_start_matches(['v', 'V']).to_string();
    let name = obj
        .get("name")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(&tag)
        .to_string();
    let html_url = obj
        .get("html_url")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| s.starts_with("https://"))
        .unwrap_or(RELEASES_PAGE)
        .to_string();
    let notes = obj
        .get("body")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    let mut assets = Vec::new();
    if let Some(list) = obj.get("assets").and_then(Value::as_array) {
        for item in list {
            let Some(asset) = item.as_object() else {
                continue;
            };
            let Some(asset_name) = asset.get("name").and_then(Value::as_str) else {
                continue;
            };
            let Some(url) = asset.get("browser_download_url").and_then(Value::as_str) else {
                continue;
            };
            if !url.starts_with("https://") {
                continue;
            }
            let digest = asset
                .get("digest")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string);
            assets.push(ReleaseAsset {
                name: asset_name.to_string(),
                url: url.to_string(),
                size: asset.get("size").and_then(Value::as_u64).unwrap_or(0),
                digest,
            });
        }
    }
    Ok(ReleaseInfo {
        tag,
        version,
        name,
        html_url,
        notes,
        assets,
    })
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct ParsedVersion {
    parts: [u64; 3],
    pre: Option<String>,
}

fn parse_version(raw: &str) -> Option<ParsedVersion> {
    let trimmed = raw.trim().trim_start_matches(['v', 'V']);
    let without_build = trimmed.split('+').next().unwrap_or(trimmed);
    let (core, pre) = match without_build.split_once('-') {
        Some((core, pre)) if !pre.is_empty() => (core, Some(pre.to_string())),
        Some((core, _)) => (core, None),
        None => (without_build, None),
    };
    let mut parts = [0u64; 3];
    let mut count = 0usize;
    for component in core.split('.') {
        if count >= 3 {
            return None;
        }
        parts[count] = component.parse::<u64>().ok()?;
        count += 1;
    }
    if count == 0 {
        return None;
    }
    Some(ParsedVersion { parts, pre })
}

fn compare_prerelease(a: Option<&str>, b: Option<&str>) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    match (a, b) {
        (None, None) => Ordering::Equal,
        (None, Some(_)) => Ordering::Greater,
        (Some(_), None) => Ordering::Less,
        (Some(x), Some(y)) => {
            let mut left = x.split('.');
            let mut right = y.split('.');
            loop {
                match (left.next(), right.next()) {
                    (None, None) => return Ordering::Equal,
                    (None, Some(_)) => return Ordering::Less,
                    (Some(_), None) => return Ordering::Greater,
                    (Some(l), Some(r)) => {
                        let ordering = match (l.parse::<u64>(), r.parse::<u64>()) {
                            (Ok(ln), Ok(rn)) => ln.cmp(&rn),
                            (Ok(_), Err(_)) => Ordering::Less,
                            (Err(_), Ok(_)) => Ordering::Greater,
                            (Err(_), Err(_)) => l.to_ascii_lowercase().cmp(&r.to_ascii_lowercase()),
                        };
                        if ordering != Ordering::Equal {
                            return ordering;
                        }
                    }
                }
            }
        }
    }
}

/// True when `candidate` is a newer SemVer than `current`.
pub fn is_newer_version(candidate: &str, current: &str) -> bool {
    let Some(candidate) = parse_version(candidate) else {
        return false;
    };
    let Some(current) = parse_version(current) else {
        return false;
    };
    match candidate.parts.cmp(&current.parts) {
        std::cmp::Ordering::Greater => true,
        std::cmp::Ordering::Less => false,
        std::cmp::Ordering::Equal => {
            compare_prerelease(candidate.pre.as_deref(), current.pre.as_deref())
                == std::cmp::Ordering::Greater
        }
    }
}

/// Download the installer to a temporary folder and return its path.
///
/// Fail-closed integrity: the asset must publish a usable `sha256:` digest,
/// and the downloaded bytes must hash to exactly that digest before anything
/// is written to disk. A mismatch or a missing digest aborts the download.
pub fn download_installer(
    asset: &ReleaseAsset,
    current_version: &str,
    mut on_progress: impl FnMut(u64, Option<u64>),
) -> Result<PathBuf, String> {
    let expected_digest = asset.digest_hex().ok_or_else(|| {
        "This release doesn't publish a SHA-256 digest for the installer, so Liora won't download it automatically. Use the release page instead.".to_string()
    })?;
    let user_agent = format!("Liora/{current_version}");
    let response = https_get(
        &asset.url,
        &user_agent,
        Some("application/octet-stream"),
        MAX_DOWNLOAD_BYTES,
        Duration::from_secs(30),
        Some(&mut on_progress),
    )?;
    if response.status != 200 {
        return Err(format!(
            "GitHub returned HTTP {} while downloading the installer.",
            response.status
        ));
    }
    if response.body.is_empty() {
        return Err("The downloaded installer was empty.".into());
    }
    if asset.size > 0 && response.body.len() as u64 != asset.size {
        return Err(format!(
            "The download was incomplete ({} of {} bytes).",
            response.body.len(),
            asset.size
        ));
    }
    let actual_digest = sha256_hex(&response.body);
    if actual_digest != expected_digest {
        return Err(
            "The downloaded installer failed its SHA-256 check and was discarded. Try again, or download manually from the release page."
                .to_string(),
        );
    }
    let dir = std::env::temp_dir().join("liora-update");
    std::fs::create_dir_all(&dir).map_err(|e| format!("Couldn't create the update folder: {e}"))?;
    let file_name = safe_installer_name(&asset.name);
    let target = dir.join(&file_name);
    let part = dir.join(format!("{file_name}.part"));
    std::fs::write(&part, &response.body)
        .map_err(|e| format!("Couldn't save the installer: {e}"))?;
    let _ = std::fs::remove_file(&target);
    std::fs::rename(&part, &target).map_err(|e| {
        let _ = std::fs::remove_file(&part);
        format!("Couldn't save the installer: {e}")
    })?;
    Ok(target)
}

fn safe_installer_name(raw: &str) -> String {
    let base = raw.rsplit(['/', '\\']).next().unwrap_or(raw);
    let cleaned: String = base
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | ' '))
        .collect();
    let cleaned = cleaned.trim().trim_matches('.');
    if cleaned.is_empty() {
        return "Liora-Setup.exe".into();
    }
    if !cleaned.to_ascii_lowercase().ends_with(".exe") {
        format!("{cleaned}.exe")
    } else {
        cleaned.to_string()
    }
}

pub fn launch_installer(path: &Path) -> Result<(), String> {
    std::process::Command::new(path)
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("Couldn't start the installer: {e}"))
}

/// Open an https URL in the system browser.
pub fn open_url(url: &str) {
    if !url.starts_with("https://") {
        return;
    }
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let _ = std::process::Command::new("rundll32.exe")
            .args(["url.dll,FileProtocolHandler", url])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn();
    }
    #[cfg(target_os = "macos")]
    {
        let _ = std::process::Command::new("open").arg(url).spawn();
    }
    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    {
        let _ = std::process::Command::new("xdg-open").arg(url).spawn();
    }
}

// ---------------------------------------------------------------------------
// Minimal HTTPS/1.1 GET client (std TcpStream + rustls + webpki-roots).
// Only GitHub's release API and its redirect target are ever contacted.
// ---------------------------------------------------------------------------

struct HttpResponse {
    status: u16,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

fn header<'a>(response: &'a HttpResponse, name: &str) -> Option<&'a str> {
    response
        .headers
        .iter()
        .find(|(key, _)| key == name)
        .map(|(_, value)| value.as_str())
}

fn https_get<F: FnMut(u64, Option<u64>)>(
    url: &str,
    user_agent: &str,
    accept: Option<&str>,
    max_bytes: usize,
    timeout: Duration,
    mut progress: Option<&mut F>,
) -> Result<HttpResponse, String> {
    let mut current = url.to_string();
    for _ in 0..6 {
        let response = https_get_once(
            &current,
            user_agent,
            accept,
            max_bytes,
            timeout,
            progress.as_deref_mut(),
        )?;
        if matches!(response.status, 301 | 302 | 303 | 307 | 308) {
            if let Some(location) = header(&response, "location") {
                current = resolve_redirect(&current, location)?;
                continue;
            }
        }
        return Ok(response);
    }
    Err("GitHub redirected too many times.".into())
}

fn resolve_redirect(base: &str, location: &str) -> Result<String, String> {
    let location = location.trim();
    if location.starts_with("https://") {
        return Ok(location.to_string());
    }
    if location.starts_with("http://") {
        return Err("Refusing an insecure redirect from GitHub.".into());
    }
    if location.starts_with('/') {
        let (host, port, _) = parse_https_url(base)?;
        let authority = if port == 443 {
            host
        } else {
            format!("{host}:{port}")
        };
        return Ok(format!("https://{authority}{location}"));
    }
    Err("GitHub returned an unsupported redirect.".into())
}

fn parse_https_url(url: &str) -> Result<(String, u16, String), String> {
    let rest = url
        .strip_prefix("https://")
        .ok_or_else(|| "Only https:// URLs are supported.".to_string())?;
    let (authority, path) = match rest.find('/') {
        Some(index) => (&rest[..index], &rest[index..]),
        None => (rest, "/"),
    };
    let (host, port) = match authority.rsplit_once(':') {
        Some((host, port)) if !host.is_empty() => {
            let port = port
                .parse::<u16>()
                .map_err(|_| "Invalid port in URL.".to_string())?;
            (host, port)
        }
        _ => (authority, 443),
    };
    if host.is_empty() || host.contains('@') {
        return Err("Invalid URL host.".into());
    }
    Ok((host.to_string(), port, path.to_string()))
}

fn https_get_once<F: FnMut(u64, Option<u64>)>(
    url: &str,
    user_agent: &str,
    accept: Option<&str>,
    max_bytes: usize,
    timeout: Duration,
    mut progress: Option<&mut F>,
) -> Result<HttpResponse, String> {
    let (host, port, path) = parse_https_url(url)?;
    let addresses: Vec<_> = (host.as_str(), port)
        .to_socket_addrs()
        .map_err(|e| format!("Couldn't resolve {host}: {e}"))?
        .collect();
    let mut last_error = None;
    let mut socket = None;
    for address in addresses {
        match TcpStream::connect_timeout(&address, timeout.min(Duration::from_secs(15))) {
            Ok(stream) => {
                socket = Some(stream);
                break;
            }
            Err(err) => last_error = Some(err),
        }
    }
    let socket = socket.ok_or_else(|| {
        format!(
            "Couldn't connect to GitHub: {}",
            last_error
                .map(|e| e.to_string())
                .unwrap_or_else(|| "no addresses returned".to_string())
        )
    })?;
    socket
        .set_read_timeout(Some(timeout))
        .map_err(|e| format!("Network setup failed: {e}"))?;
    socket
        .set_write_timeout(Some(timeout))
        .map_err(|e| format!("Network setup failed: {e}"))?;

    let mut roots = rustls::RootCertStore::empty();
    roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let config = rustls::ClientConfig::builder_with_provider(provider)
        .with_protocol_versions(&[&rustls::version::TLS13])
        .map_err(|e| format!("TLS setup failed: {e}"))?
        .with_root_certificates(roots)
        .with_no_client_auth();
    let server_name = rustls::pki_types::ServerName::try_from(host.clone())
        .map_err(|_| format!("Invalid host name: {host}"))?;
    let connection = rustls::ClientConnection::new(Arc::new(config), server_name)
        .map_err(|e| format!("TLS setup failed: {e}"))?;
    let mut tls = rustls::StreamOwned::new(connection, socket);

    let authority = if port == 443 {
        host.clone()
    } else {
        format!("{host}:{port}")
    };
    let request = format!(
        "GET {path} HTTP/1.1\r\nHost: {authority}\r\nUser-Agent: {user_agent}\r\nAccept: {}\r\nAccept-Encoding: identity\r\nConnection: close\r\n\r\n",
        accept.unwrap_or("*/*")
    );
    tls.write_all(request.as_bytes())
        .map_err(|e| format!("Couldn't send the request to GitHub: {e}"))?;
    tls.flush()
        .map_err(|e| format!("Couldn't send the request to GitHub: {e}"))?;

    // Read until the end of the response headers.
    let mut raw = Vec::with_capacity(16 * 1024);
    let mut buffer = [0u8; 16 * 1024];
    let header_end;
    loop {
        if let Some(position) = find_bytes(&raw, b"\r\n\r\n") {
            header_end = position + 4;
            break;
        }
        if raw.len() > 64 * 1024 {
            return Err("GitHub's response headers were too large.".into());
        }
        let read = tls
            .read(&mut buffer)
            .map_err(|e| format!("Couldn't read GitHub's response: {e}"))?;
        if read == 0 {
            return Err("GitHub closed the connection before responding.".into());
        }
        raw.extend_from_slice(&buffer[..read]);
    }
    let head = String::from_utf8_lossy(&raw[..header_end]);
    let mut lines = head.split("\r\n");
    let status_line = lines.next().unwrap_or("");
    let status = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|value| value.parse::<u16>().ok())
        .ok_or_else(|| "GitHub returned an unreadable response.".to_string())?;
    let mut headers = Vec::new();
    for line in lines {
        if line.trim().is_empty() {
            continue;
        }
        if let Some((key, value)) = line.split_once(':') {
            headers.push((key.trim().to_ascii_lowercase(), value.trim().to_string()));
        }
    }
    let mut headers = headers;
    headers.shrink_to_fit();

    let chunked = headers.iter().any(|(key, value)| {
        key == "transfer-encoding" && value.to_ascii_lowercase().contains("chunked")
    });
    let content_length = headers
        .iter()
        .find(|(key, _)| key == "content-length")
        .and_then(|(_, value)| value.parse::<u64>().ok());

    let mut body = raw[header_end..].to_vec();
    if chunked {
        let mut encoded = body;
        loop {
            let read = tls
                .read(&mut buffer)
                .map_err(|e| format!("Couldn't read GitHub's response: {e}"))?;
            if read == 0 {
                break;
            }
            encoded.extend_from_slice(&buffer[..read]);
            if encoded.len() > max_bytes + 64 * 1024 {
                return Err("GitHub's response was larger than expected.".into());
            }
            if let Some(callback) = progress.as_deref_mut() {
                callback(encoded.len() as u64, content_length);
            }
        }
        body = decode_chunked(&encoded)?;
    } else if let Some(length) = content_length {
        if length > max_bytes as u64 {
            return Err(format!(
                "The file on GitHub is too large ({} MB).",
                length / (1024 * 1024)
            ));
        }
        if body.len() > length as usize {
            body.truncate(length as usize);
        }
        while (body.len() as u64) < length {
            let remaining = (length - body.len() as u64) as usize;
            let want = remaining.min(buffer.len());
            let read = tls
                .read(&mut buffer[..want])
                .map_err(|e| format!("Couldn't read GitHub's response: {e}"))?;
            if read == 0 {
                return Err("The connection closed before the download finished.".into());
            }
            body.extend_from_slice(&buffer[..read]);
            if let Some(callback) = progress.as_deref_mut() {
                callback(body.len() as u64, Some(length));
            }
        }
    } else {
        loop {
            let read = tls
                .read(&mut buffer)
                .map_err(|e| format!("Couldn't read GitHub's response: {e}"))?;
            if read == 0 {
                break;
            }
            body.extend_from_slice(&buffer[..read]);
            if body.len() > max_bytes {
                return Err("GitHub's response was larger than expected.".into());
            }
            if let Some(callback) = progress.as_deref_mut() {
                callback(body.len() as u64, None);
            }
        }
    }
    if body.len() > max_bytes {
        return Err("GitHub's response was larger than expected.".into());
    }
    Ok(HttpResponse {
        status,
        headers,
        body,
    })
}

fn find_bytes(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || haystack.len() < needle.len() {
        return None;
    }
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

fn decode_chunked(encoded: &[u8]) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    let mut offset = 0usize;
    loop {
        let line_end = find_bytes(&encoded[offset..], b"\r\n")
            .map(|position| offset + position)
            .ok_or_else(|| "GitHub returned a malformed chunked response.".to_string())?;
        let size_line = std::str::from_utf8(&encoded[offset..line_end])
            .map_err(|_| "GitHub returned a malformed chunked response.".to_string())?;
        let size_hex = size_line.split(';').next().unwrap_or("").trim();
        let size = usize::from_str_radix(size_hex, 16)
            .map_err(|_| "GitHub returned a malformed chunked response.".to_string())?;
        offset = line_end + 2;
        if size == 0 {
            break;
        }
        if offset + size + 2 > encoded.len() {
            return Err("GitHub returned a truncated response.".into());
        }
        out.extend_from_slice(&encoded[offset..offset + size]);
        offset += size + 2;
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_release_json() -> &'static str {
        r#"{
            "tag_name": "v0.2.0",
            "name": "Liora 0.2.0",
            "html_url": "https://github.com/learnerarchitecture-debug/Liora/releases/tag/v0.2.0",
            "body": "Faster transfers.\n\n- Fixes",
            "draft": false,
            "prerelease": false,
            "assets": [
                {"name": "Liora-Setup-0.2.0-x64.exe", "browser_download_url": "https://github.com/x/y/releases/download/v0.2.0/Liora-Setup-0.2.0-x64.exe", "size": 8000000},
                {"name": "Liora-0.2.0-universal.apk", "browser_download_url": "https://github.com/x/y/releases/download/v0.2.0/Liora-0.2.0-universal.apk", "size": 40000000},
                {"name": "SHA256SUMS", "browser_download_url": "https://github.com/x/y/releases/download/v0.2.0/SHA256SUMS", "size": 100}
            ]
        }"#
    }

    #[test]
    fn parses_release_and_picks_windows_installer() {
        let release = parse_release(sample_release_json()).unwrap();
        assert_eq!(release.tag, "v0.2.0");
        assert_eq!(release.version, "0.2.0");
        assert_eq!(release.name, "Liora 0.2.0");
        assert_eq!(release.assets.len(), 3);
        assert!(release.notes.contains("Faster transfers"));
        let asset = release.windows_asset().unwrap();
        assert_eq!(asset.name, "Liora-Setup-0.2.0-x64.exe");
        assert_eq!(asset.size, 8_000_000);
    }

    #[test]
    fn platform_asset_only_offers_installer_on_windows() {
        let release = parse_release(sample_release_json()).unwrap();
        #[cfg(target_os = "windows")]
        {
            let asset = release.platform_asset().unwrap();
            assert_eq!(asset.name, "Liora-Setup-0.2.0-x64.exe");
        }
        #[cfg(not(target_os = "windows"))]
        {
            // Linux/macOS builds have no in-app installer flow yet; the UI must
            // fall back to the release page instead of offering the .exe.
            assert!(release.platform_asset().is_none());
        }
    }

    #[test]
    fn rejects_unexpected_release_json() {
        assert!(parse_release("not json").is_err());
        assert!(parse_release(r#"{"body":"no tag"}"#).is_err());
    }

    #[test]
    fn version_comparison_handles_prereleases() {
        assert!(is_newer_version("v0.2.0", "0.1.0"));
        assert!(!is_newer_version("v0.1.0", "0.1.0"));
        assert!(!is_newer_version("v0.0.9", "0.1.0"));
        assert!(is_newer_version("v1.0.0", "0.9.9"));
        assert!(!is_newer_version("v0.1.0-beta.1", "0.1.0"));
        assert!(is_newer_version("v0.1.0", "0.1.0-beta.1"));
        assert!(is_newer_version("v0.1.0-beta.2", "0.1.0-beta.1"));
        assert!(!is_newer_version("garbage", "0.1.0"));
    }

    #[test]
    fn parses_https_urls() {
        let (host, port, path) =
            parse_https_url("https://api.github.com/repos/a/b/releases/latest").unwrap();
        assert_eq!(host, "api.github.com");
        assert_eq!(port, 443);
        assert_eq!(path, "/repos/a/b/releases/latest");
        assert!(parse_https_url("http://example.com/").is_err());
        assert!(parse_https_url("https://user@example.com/").is_err());
    }

    #[test]
    fn resolves_redirects() {
        assert_eq!(
            resolve_redirect(
                "https://github.com/x",
                "https://objects.githubusercontent.com/file"
            )
            .unwrap(),
            "https://objects.githubusercontent.com/file"
        );
        assert_eq!(
            resolve_redirect("https://api.github.com/x", "/repositories/1").unwrap(),
            "https://api.github.com/repositories/1"
        );
        assert!(resolve_redirect("https://github.com/x", "http://insecure.example").is_err());
    }

    #[test]
    fn decodes_chunked_bodies() {
        let raw = b"5\r\nhello\r\n6\r\n world\r\n0\r\n\r\n";
        assert_eq!(decode_chunked(raw).unwrap(), b"hello world");
        assert!(decode_chunked(b"zz\r\n").is_err());
        assert!(decode_chunked(b"10\r\nshort").is_err());
    }

    #[test]
    fn sanitizes_installer_names() {
        assert_eq!(
            safe_installer_name("Liora-Setup-0.2.0-x64.exe"),
            "Liora-Setup-0.2.0-x64.exe"
        );
        assert_eq!(safe_installer_name("../../evil.exe"), "evil.exe");
        assert_eq!(safe_installer_name(""), "Liora-Setup.exe");
    }

    #[test]
    fn parses_sha256_digests_fail_closed() {
        let hex = "a".repeat(64);
        assert_eq!(
            parse_sha256_digest(&format!("sha256:{hex}")),
            Some(hex.clone())
        );
        let upper = "ABCDEF0123456789".repeat(4);
        assert_eq!(
            parse_sha256_digest(&format!("SHA256:{upper}")),
            Some(upper.to_ascii_lowercase())
        );
        assert_eq!(parse_sha256_digest("sha512:deadbeef"), None);
        assert_eq!(parse_sha256_digest("sha256:not-hex"), None);
        assert_eq!(
            parse_sha256_digest(&format!("sha256:{}", "a".repeat(63))),
            None
        );
        assert_eq!(parse_sha256_digest(""), None);
    }

    #[test]
    fn release_asset_exposes_digest_only_when_valid() {
        let release = parse_release(
            r#"{
                "tag_name": "v0.2.0",
                "assets": [
                    {"name": "Liora-Setup-0.2.0-x64.exe", "browser_download_url": "https://github.com/x/y/releases/download/v0.2.0/Liora-Setup-0.2.0-x64.exe", "size": 10, "digest": "sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"},
                    {"name": "Liora-0.2.0-universal.apk", "browser_download_url": "https://github.com/x/y/releases/download/v0.2.0/Liora-0.2.0-universal.apk", "size": 10}
                ]
            }"#,
        )
        .unwrap();
        assert_eq!(
            release.assets[0].digest_hex().as_deref(),
            Some("0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef")
        );
        assert_eq!(release.assets[1].digest_hex(), None);
    }

    #[test]
    fn computes_sha256_of_known_vector() {
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn refuses_to_download_without_a_digest() {
        let asset = ReleaseAsset {
            name: "Liora-Setup-0.2.0-x64.exe".into(),
            url: "https://example.invalid/Liora-Setup.exe".into(),
            size: 0,
            digest: None,
        };
        let err = download_installer(&asset, "0.1.0", |_, _| {}).unwrap_err();
        assert!(err.contains("SHA-256"));
    }
}
