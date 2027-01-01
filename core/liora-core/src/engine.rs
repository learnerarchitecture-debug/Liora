//! Engine facade: background orchestrator plus polled snapshot model.
//!
//! Public contract (frozen for `liora-ffi`, the Windows desktop app, and the
//! Flutter app):
//!
//! * `Engine::new(EngineConfig) -> Result<Engine, String>`
//! * `Engine::snapshot() -> model::Snapshot`
//! * `Engine::snapshot_json() -> String`
//! * `Engine::command_json(&str) -> String` returning `{"ok":true}` or
//!   `{"ok":false,"error":"..."}`
//! * `Engine::shutdown()`
//!
//! Internals: a pairing-offer listener thread performs host handshakes; a
//! per-session thread owns the sequenced control connection (`CtrlConn`) and
//! drives manifest review, data-channel tickets, part dispatch (sender) or part
//! verification/publish (receiver), pause/resume/cancel, and terminal results.
//! Snapshot state is guarded by one mutex and polled by the UI layers.

use std::collections::{HashMap, HashSet, VecDeque};
use std::net::{IpAddr, Ipv4Addr, TcpListener};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use liora_crypto::code as codec;
use liora_crypto::qr::{self, HostRole, PairUri};
use liora_crypto::tls::{self, TlsCert};
use liora_crypto::{
    EXPORTER_CONTEXT_RESUME_PREFIX, EXPORTER_LABEL_BIND, EXPORTER_LABEL_DATA, MODE_CODE, MODE_QR,
    MODE_TRUSTED, ROLE_HOST_RECEIVER, ROLE_HOST_SENDER,
};
use liora_discovery::{Advert, DiscoveryHandle, Peer};
use liora_proto::ProtoError;
use liora_proto::framing::PROTOCOL_VERSION;
use liora_proto::manifest::{KIND_DIR, KIND_FILE, ManifestAssembler, ValidatedManifest};
use liora_proto::msg;
use liora_storage::{self as storage, Classification};
use liora_transfer::{self as transfer, SourceManifest, chunk_manifest};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use zeroize::Zeroize;

use crate::handshake::{
    self, CAP_RESUME, JoinError, LOCAL_CAPS, Offer, OfferSlot, SessionInfo, host_handshake,
    host_trusted_handshake,
};
use crate::identity::DeviceIdentity;
use crate::model::*;
use crate::tlsconn::{CtrlConn, TlsConn, hmac_sha256, write_raw_envelope, write_raw_goaway};
use crate::trust::{TrustLookup, TrustStore};
use crate::workers::{
    self, Fatal, ReceiverShared, RecvFile, RecvParts, ResumeCandidate, SenderCtx, TicketState,
};

/// Debug trace, enabled with the `LIORA_DEBUG` environment variable.
macro_rules! edbg {
    ($($arg:tt)*) => {
        if std::env::var_os("LIORA_DEBUG").is_some() {
            eprintln!("[liora-engine] {}", format!($($arg)*));
        }
    };
}

/// Offer lifetime (doc 06 §2.1): 30 seconds, set once, never extended.
const OFFER_TTL: Duration = Duration::from_secs(30);
/// Data-channel tickets issued per session (doc 06 §7.3: 8).
const DATA_TICKETS: usize = 8;
/// Maximum manifest entries surfaced in the review view (JSON size bound).
const MANIFEST_VIEW_CAP: usize = 1_000;
/// Grace window before pending files are cleaned up on a lost connection
/// (doc 06 §10.1: absolute 10 minutes from first disconnect).
const RESUME_GRACE: Duration = Duration::from_millis(600_000);
/// Trusted-receive arming window (doc 06 §6.4: 5 minutes).
const TRUSTED_RECEIVE_WINDOW: Duration = Duration::from_secs(300);
/// Test-only grace/resume-window override (debug builds, `LIORA_TEST_GRACE_MS`
/// / `LIORA_TEST_RESUME_WINDOW_MS`). Production always uses the protocol values.
fn resume_grace() -> Duration {
    if cfg!(debug_assertions) {
        if let Ok(v) = std::env::var("LIORA_TEST_GRACE_MS") {
            if let Ok(ms) = v.parse::<u64>() {
                return Duration::from_millis(ms.max(50));
            }
        }
    }
    RESUME_GRACE
}
fn resume_window() -> Duration {
    if cfg!(debug_assertions) {
        if let Ok(v) = std::env::var("LIORA_TEST_RESUME_WINDOW_MS") {
            if let Ok(ms) = v.parse::<u64>() {
                return Duration::from_millis(ms.max(200));
            }
        }
    }
    Duration::from_secs(30)
}

/// Engine configuration provided by the platform shell.
#[derive(Clone, Debug)]
pub struct EngineConfig {
    /// Directory for identity and small persisted state.
    pub data_dir: PathBuf,
    /// Receiver publish root (e.g. `Downloads/Liora` on desktop, app-internal
    /// staging root on Android).
    pub download_root: PathBuf,
    /// Optional device alias advertised to peers.
    pub alias: Option<String>,
    /// Enable UDP discovery responder/querier.
    pub discovery: bool,
    /// Control listener port; 0 picks an ephemeral port.
    pub listen_port: u16,
    /// Allow joining loopback endpoints (integration tests only).
    pub allow_loopback_join: bool,
    /// Receiver storage layout: `"categories"` (default), `"single_folder"`,
    /// or `"as_shared"`. The first two place files under `<root>/<Category>/...`
    /// (single-folder means the user picked the root `R` directly with no extra
    /// Liora level, doc 08 §3.3); `as_shared` recreates the sender's folder
    /// structure verbatim under the root.
    pub layout: String,
    /// Explicit receiver root that takes precedence over both the persisted
    /// root and `download_root`. The Android shell sets this for the opt-in
    /// direct-to-Downloads mode, which must force the public `Download/Liora`
    /// folder even when a custom root was persisted earlier.
    pub root_override: Option<PathBuf>,
}

impl Default for EngineConfig {
    fn default() -> Self {
        EngineConfig {
            data_dir: PathBuf::from(".liora"),
            download_root: PathBuf::from("Downloads/Liora"),
            alias: None,
            discovery: false,
            listen_port: 0,
            allow_loopback_join: false,
            layout: "categories".into(),
            root_override: None,
        }
    }
}

impl EngineConfig {
    fn from_json(v: &Value) -> Result<EngineConfig, String> {
        let data_dir = v
            .get("data_dir")
            .and_then(Value::as_str)
            .ok_or("missing data_dir")?;
        let download_root = v
            .get("download_root")
            .and_then(Value::as_str)
            .ok_or("missing download_root")?;
        Ok(EngineConfig {
            data_dir: PathBuf::from(data_dir),
            download_root: PathBuf::from(download_root),
            alias: v.get("alias").and_then(Value::as_str).map(String::from),
            discovery: v.get("discovery").and_then(Value::as_bool).unwrap_or(false),
            listen_port: v.get("listen_port").and_then(Value::as_u64).unwrap_or(0) as u16,
            allow_loopback_join: v
                .get("allow_loopback_join")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            layout: v
                .get("layout")
                .and_then(Value::as_str)
                .unwrap_or("categories")
                .to_string(),
            root_override: v
                .get("root_override")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(PathBuf::from),
        })
    }
}

/// Persisted per-device settings (doc 08 §2): storage layout, the user-chosen
/// receiver root, and the sender bandwidth cap. Loaded from
/// `<data_dir>/settings.json`, written crash-safely by `set_storage` /
/// `set_bandwidth_limit`.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct SettingsFile {
    layout: String,
    /// Sender bandwidth cap in bytes/sec (0 = unlimited).
    #[serde(default)]
    bandwidth_bps: u64,
    /// User-chosen receiver root ("" = use the platform default from
    /// `EngineConfig`). Restored on startup when the folder still exists or
    /// can be recreated; an explicit `root_override` wins over it.
    #[serde(default)]
    download_root: String,
    /// Keep trusted receive armed indefinitely (auto re-arm while foregrounded)
    /// instead of the 5-minute manual window. Manifest approval still applies.
    #[serde(default)]
    trusted_receive_always: bool,
    /// Device ids (hex bundle hashes) of trusted devices whose incoming files
    /// are accepted automatically. Empty by default — the normal "review and
    /// accept" manifest gate is unchanged unless the user opts a device in.
    /// Stored here (not in the integrity-tagged trust store) so adding it can
    /// never invalidate existing `trust.json` files.
    #[serde(default)]
    auto_accept_device_ids: Vec<String>,
}

/// Sanity ceiling for a bandwidth cap (10 GiB/s). Anything larger is treated as
/// a malformed value and clamped, so a bad config can never "unlimit" by
/// overflow or wedge the limiter.
const MAX_BANDWIDTH_BPS: u64 = 10 * 1024 * 1024 * 1024;

fn settings_path(data_dir: &Path) -> PathBuf {
    data_dir.join("settings.json")
}

fn load_settings(data_dir: &Path) -> SettingsFile {
    std::fs::read_to_string(settings_path(data_dir))
        .ok()
        .and_then(|raw| serde_json::from_str::<SettingsFile>(&raw).ok())
        .unwrap_or_default()
}

/// Normalize a persisted/queried bandwidth cap: clamp to [`MAX_BANDWIDTH_BPS`].
fn clamp_bandwidth(bps: u64) -> u64 {
    bps.min(MAX_BANDWIDTH_BPS)
}

fn save_settings(
    data_dir: &Path,
    layout: &str,
    bandwidth_bps: u64,
    download_root: &str,
) -> Result<(), String> {
    // Read-modify-write so unrelated persisted fields (e.g. the trusted-receive
    // mode) survive a storage or bandwidth update.
    let mut s = load_settings(data_dir);
    s.layout = layout.to_string();
    s.bandwidth_bps = clamp_bandwidth(bandwidth_bps);
    s.download_root = download_root.to_string();
    write_settings_file(data_dir, &s)
}

/// Write a full [`SettingsFile`] crash-safely. Used by the bulk setters and by
/// read-modify-write updaters (e.g. the trusted-receive-always toggle) so a
/// partial update never drops unrelated fields.
fn write_settings_file(data_dir: &Path, settings: &SettingsFile) -> Result<(), String> {
    let raw = serde_json::to_vec_pretty(settings).map_err(|e| e.to_string())?;
    storage::atomic_write_bytes(&settings_path(data_dir), &raw)
        .map(|_| ())
        .map_err(|e| e.to_string())
}

// ---------------------------------------------------------------------------
// Internal runtime state
// ---------------------------------------------------------------------------

/// Commands the engine forwards into the active session thread.
#[derive(Clone, Copy, Debug)]
enum SessionCmd {
    Accept,
    Decline,
    Pause,
    Resume,
    Cancel,
    /// The peer was forgotten or the identity was reset: close this session
    /// with `GoAway{SESSION_ENDED}` and clean up.
    Revoke,
}

/// Live pairing-offer runtime (listener thread + offer slot).
struct OfferRuntime {
    slot: Arc<Mutex<OfferSlot>>,
    deadline: Instant,
    #[allow(dead_code)]
    port: u16,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

/// Live session runtime.
struct SessionRuntime {
    token: u64,
    cmd_tx: Sender<SessionCmd>,
    #[allow(dead_code)]
    session_id: [u8; 16],
    #[allow(dead_code)]
    is_sender: bool,
    #[allow(dead_code)]
    thread: Option<JoinHandle<()>>,
}

/// Armed trusted-receive listener runtime (doc 06 §6.4).
struct TrustedReceiveRuntime {
    deadline: Instant,
    #[allow(dead_code)]
    port: u16,
    stop: Arc<AtomicBool>,
    #[allow(dead_code)]
    thread: Option<JoinHandle<()>>,
    /// True when armed in "always receive" mode: no expiry, auto re-arms while
    /// foregrounded. Manifest approval still gates every transfer.
    persistent: bool,
}

/// The most recent QR/CODE session peer, kept so the user can opt in to
/// trusting it ("Trust this device") without re-pairing.
#[derive(Clone)]
struct PendingTrust {
    peer_identity: liora_crypto::identity::IdentityPublic,
    alias: String,
    phrase: String,
    mode: u8,
}

struct State {
    snap: Snapshot,
    offer: Option<OfferRuntime>,
    session: Option<SessionRuntime>,
    outgoing: Option<SourceManifest>,
    next_token: u64,
    radar_stop: Option<Arc<AtomicBool>>,
    /// Armed trusted-receive window (None when disarmed).
    trusted_receive: Option<TrustedReceiveRuntime>,
    /// App foreground state; leaving the foreground disarms trusted receive.
    foreground: bool,
    /// Addresses seen when trusted receive was armed (interface-change disarm).
    trusted_receive_ips: Vec<Ipv4Addr>,
    /// Last observed local LAN addresses; a change re-advertises so peers learn
    /// the new address after a network switch (see `tick`).
    last_network_ips: Vec<Ipv4Addr>,
    /// Absolute resume-grace deadline while a session is reconnecting.
    reconnect_deadline: Option<Instant>,
    /// In-memory session security activity, newest first (doc 03 §4.11).
    activity: VecDeque<SecurityActivityView>,
    /// Last QR/CODE session peer pending a trust opt-in.
    pending_trust: Option<PendingTrust>,
}

/// Shared engine internals, referenced by every background thread.
struct EngineInner {
    cfg: EngineConfig,
    /// Device identity; wrapped so Security Center can reset it live.
    identity: Mutex<Arc<DeviceIdentity>>,
    state: Mutex<State>,
    advert: Arc<Mutex<Option<Advert>>>,
    peers: Arc<Mutex<HashMap<String, Peer>>>,
    discovery: Mutex<Option<DiscoveryHandle>>,
    disc_id: String,
    lan_cache: Mutex<(Instant, Vec<Ipv4Addr>)>,
    /// Locally trusted devices with keyed integrity tag (fail-closed).
    trust: Mutex<TrustStore>,
    /// Current storage layout (`categories` / `single_folder`).
    layout: Mutex<String>,
    /// Effective receiver root (may differ from `cfg.download_root` when the
    /// user picks a single-folder root, doc 08 §3.3).
    storage_root: Mutex<PathBuf>,
    /// Live sender bandwidth cap in bytes/sec (0 = unlimited). Shared with every
    /// active sender worker so `set_bandwidth_limit` retunes a running transfer.
    bandwidth: Arc<AtomicU64>,
    /// Keep trusted receive armed indefinitely (auto re-arm while foregrounded).
    /// Mirrors `settings.json` `trusted_receive_always` for cheap `tick` reads.
    trusted_receive_always: AtomicBool,
    /// Device ids whose incoming files are auto-accepted (mirrors
    /// `settings.json` `auto_accept_device_ids`). Empty by default.
    auto_accept: Mutex<std::collections::HashSet<String>>,
    /// Debug-build only test hook: drop the live session's control socket so
    /// the resume path can be exercised end to end in loopback tests.
    #[cfg(debug_assertions)]
    drop_control: AtomicBool,
}

/// Cloneable engine handle. Background work is performed by owned threads.
#[derive(Clone)]
pub struct Engine {
    inner: Arc<EngineInner>,
}

// ---------------------------------------------------------------------------
// Small helpers
// ---------------------------------------------------------------------------

fn hex_encode(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        use std::fmt::Write as _;
        let _ = write!(s, "{b:02x}");
    }
    s
}

fn session_short(id: &[u8; 16]) -> String {
    hex_encode(&id[..4])
}

/// Short display fingerprint of a hybrid public identity: the first 8 bytes of
/// the identity bundle hash, hex, space-separated (e.g. `A1 B2 … `). Used for
/// both the local device (Security Center) and the session peer.
fn identity_fingerprint(identity: &liora_crypto::identity::IdentityPublic) -> String {
    let hash = identity.bundle_hash();
    hash[..8]
        .iter()
        .map(|b| format!("{b:02X}"))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Human-readable byte count for user-facing messages (e.g. "1.9 GiB").
fn human_bytes(n: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KiB", "MiB", "GiB", "TiB"];
    let mut value = n as f64;
    let mut unit = 0usize;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{n} B")
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

/// Disk-space preflight for accepting a manifest. Returns `Ok(())` when the
/// destination can hold `needed` bytes **or** when the free space cannot be
/// determined (fail-open: a transfer is never blocked solely because the OS did
/// not report free space). Returns `Err` with an actionable message only when
/// the destination is definitively too small.
fn check_disk_space(inner: &EngineInner, needed: u64) -> Result<(), String> {
    if needed == 0 {
        return Ok(());
    }
    let root = inner.download_root();
    match storage::disk::free_space(&root) {
        None => Ok(()), // unknown: do not block the transfer
        Some(free) if free >= needed => Ok(()),
        Some(free) => Err(format!(
            "Not enough free space: this transfer needs {} but only {} is available on the destination. Free up space, pick a different folder, or decline.",
            human_bytes(needed),
            human_bytes(free)
        )),
    }
}

/// Receiver storage layouts:
/// - `categories` (default): files under `<root>/<Category>/...`
/// - `single_folder`: same, but the user picked the root directly
/// - `as_shared`: the sender's folder structure verbatim under `<root>/...`
fn is_known_layout(layout: &str) -> bool {
    matches!(layout, "categories" | "single_folder" | "as_shared")
}

fn is_session_active(phase: &str) -> bool {
    matches!(
        phase,
        "connecting"
            | "selecting"
            | "awaiting_manifest"
            | "manifest_review"
            | "waiting_accept"
            | "preparing"
            | "transferring"
            | "paused"
            | "reconnecting"
    )
}

fn is_terminal(phase: &str) -> bool {
    matches!(phase, "completed" | "declined" | "cancelled" | "failed")
}

fn mode_str(mode: u8) -> &'static str {
    if mode == MODE_QR {
        "qr"
    } else if mode == MODE_CODE {
        "code"
    } else {
        "trusted"
    }
}

/// Generic, user-safe copy for a post-auth reason code (doc 06 §11.2). Never
/// contains file names, paths, or peer data.
fn reason_message(code: u32) -> &'static str {
    match code {
        2000 => "The file list was not valid.",
        2001 => "The transfer was too large.",
        2002 => "The destination check failed.",
        2003 => "A data part was out of range.",
        2004 => "Data channel authorization failed.",
        2005 => "A file failed its integrity check.",
        2006 => "Storing the file failed.",
        2007 => "A source file changed during transfer.",
        2008 => "The resume window expired.",
        2009 => "A protocol error ended the session.",
        2010 => "An unsupported capability was required.",
        2011 => "The transfer was cancelled.",
        2012 => "The receiver declined the transfer.",
        2013 => "The resume grace period expired.",
        2014 => "An internal error ended the session.",
        2015 => "Dangerous content was detected and blocked.",
        _ => "The transfer failed.",
    }
}

fn session_complete(result: u32, reason: u32, files: u64, bytes: u64) -> msg::SessionComplete {
    msg::SessionComplete {
        result,
        reason,
        files_delivered: files,
        bytes_delivered: bytes,
    }
}

fn control_command(command: u32) -> msg::ControlCommand {
    msg::ControlCommand { command }
}

// ControlCommand values (doc 06 §8.3).
const CMD_PAUSE: u32 = 1;
const CMD_RESUME: u32 = 2;
const CMD_CANCEL: u32 = 3;
const CMD_PAUSED: u32 = 4;

// SessionComplete result values (doc 06 §4.3).
const RES_OK: u32 = 1;
const RES_DECLINED: u32 = 2;
const RES_CANCELLED: u32 = 3;
const RES_FAILED: u32 = 4;

// GoAway codes (doc 06 §11.1).
const GOAWAY_RESUME_FAILED: u32 = 1004;
const GOAWAY_SESSION_ENDED: u32 = 1005;

/// Terminal failure raised inside a session body: `(reason_code, message)`.
type Fail = (u32, String);

/// A received `ResumeGrant` (sender side) or issued grant (receiver side).
struct ResumeGrantInfo {
    token_id: [u8; 16],
    secret: [u8; 32],
    next_epoch: u32,
}

impl Drop for ResumeGrantInfo {
    fn drop(&mut self) {
        self.secret.zeroize();
    }
}

/// Resume exporter binding context: `"liora/1-resume" || session_id`.
fn resume_context(session_id: &[u8; 16]) -> Vec<u8> {
    let mut c = Vec::with_capacity(EXPORTER_CONTEXT_RESUME_PREFIX.len() + 16);
    c.extend_from_slice(EXPORTER_CONTEXT_RESUME_PREFIX);
    c.extend_from_slice(session_id);
    c
}

/// `ResumeAuth` MAC (doc 06 §10.3 step 2).
fn resume_auth_mac(
    secret: &[u8; 32],
    exporter_r: &[u8; 32],
    session_id: &[u8; 16],
    token_id: &[u8; 16],
    epoch: u32,
) -> [u8; 32] {
    hmac_sha256(
        secret,
        &[
            b"liora/1 resume auth",
            exporter_r.as_slice(),
            session_id.as_slice(),
            token_id.as_slice(),
            &epoch.to_be_bytes(),
        ],
    )
}

/// `ResumeAck` MAC (doc 06 §10.3 step 4).
fn resume_ack_mac(
    secret: &[u8; 32],
    exporter_r: &[u8; 32],
    session_id: &[u8; 16],
    token_id: &[u8; 16],
    epoch: u32,
) -> [u8; 32] {
    hmac_sha256(
        secret,
        &[
            b"liora/1 resume ack",
            exporter_r.as_slice(),
            session_id.as_slice(),
            token_id.as_slice(),
            &epoch.to_be_bytes(),
        ],
    )
}

/// Build a fresh `ResumeGrant` for `next_epoch`.
fn new_resume_grant(next_epoch: u32) -> Result<ResumeGrantInfo, String> {
    let token_id = liora_crypto::rng::bytes::<16>().map_err(|e| e.to_string())?;
    let secret = liora_crypto::rng::bytes::<32>().map_err(|e| e.to_string())?;
    Ok(ResumeGrantInfo {
        token_id,
        secret,
        next_epoch,
    })
}

// ---------------------------------------------------------------------------
// Engine construction
// ---------------------------------------------------------------------------

impl Engine {
    /// Create the engine and start its background workers.
    pub fn new(cfg: EngineConfig) -> Result<Engine, String> {
        std::fs::create_dir_all(&cfg.data_dir).map_err(|e| format!("data dir: {e}"))?;
        std::fs::create_dir_all(&cfg.download_root).map_err(|e| format!("download root: {e}"))?;
        let identity = DeviceIdentity::load_or_create(&cfg.data_dir)?;
        let alias = cfg
            .alias
            .as_deref()
            .map(|a| liora_discovery::sanitize_name(a, 32))
            .unwrap_or_else(|| "Liora Device".into());
        let trust = TrustStore::load(&cfg.data_dir);
        // A persisted `settings.json` layout wins over the platform default so
        // the user's choice survives restarts. Same for the bandwidth cap.
        let settings = load_settings(&cfg.data_dir);
        // Capture before `settings.layout` is moved below (bool is Copy).
        let trusted_receive_always = settings.trusted_receive_always;
        let layout = Some(settings.layout)
            .filter(|l| is_known_layout(l))
            .or_else(|| is_known_layout(&cfg.layout).then(|| cfg.layout.clone()))
            .unwrap_or_else(|| "categories".into());
        let bandwidth_bps = clamp_bandwidth(settings.bandwidth_bps);
        // The user-chosen receiver root persists across restarts. It is only
        // honored when the folder still exists or can be recreated (e.g. an
        // unmounted SD card falls back to the platform default). An explicit
        // `root_override` (Android direct-to-Downloads mode) wins over both.
        let trimmed_root = settings.download_root.trim();
        let persisted_root = (!trimmed_root.is_empty())
            .then(|| PathBuf::from(trimmed_root))
            .filter(|p| p.is_dir() || std::fs::create_dir_all(p).is_ok());
        let initial_root = cfg
            .root_override
            .clone()
            .or(persisted_root)
            .unwrap_or_else(|| cfg.download_root.clone());
        std::fs::create_dir_all(&initial_root).map_err(|e| format!("download root: {e}"))?;
        let snap = Snapshot {
            phase: "idle".into(),
            local_alias: alias,
            download_root: initial_root.display().to_string(),
            discoverable: false,
            storage_layout: layout.clone(),
            bandwidth_limit_bps: bandwidth_bps,
            trusted_receive_always,
            ..Default::default()
        };
        let inner = Arc::new(EngineInner {
            cfg,
            identity: Mutex::new(Arc::new(identity)),
            state: Mutex::new(State {
                snap,
                offer: None,
                session: None,
                outgoing: None,
                next_token: 1,
                radar_stop: None,
                trusted_receive: None,
                foreground: true,
                trusted_receive_ips: Vec::new(),
                last_network_ips: Vec::new(),
                reconnect_deadline: None,
                activity: VecDeque::new(),
                pending_trust: None,
            }),
            advert: Arc::new(Mutex::new(None)),
            peers: Arc::new(Mutex::new(HashMap::new())),
            discovery: Mutex::new(None),
            disc_id: liora_discovery::random_discovery_id(),
            lan_cache: Mutex::new((Instant::now() - Duration::from_secs(10), Vec::new())),
            trust: Mutex::new(trust),
            layout: Mutex::new(layout.clone()),
            storage_root: Mutex::new(initial_root),
            bandwidth: Arc::new(AtomicU64::new(bandwidth_bps)),
            trusted_receive_always: AtomicBool::new(trusted_receive_always),
            auto_accept: Mutex::new(settings.auto_accept_device_ids.into_iter().collect()),
            #[cfg(debug_assertions)]
            drop_control: AtomicBool::new(false),
        });
        {
            let mut st = inner.state.lock().unwrap();
            st.snap.download_root = inner.storage_root.lock().unwrap().display().to_string();
        }
        inner.refresh_trust_snapshot();
        if inner.cfg.discovery {
            let handle = liora_discovery::spawn(inner.advert.clone(), inner.peers.clone());
            *inner.discovery.lock().unwrap() = Some(handle);
        }
        inner.sync_advert();
        Ok(Engine { inner })
    }

    /// Build an engine from the FFI config JSON.
    pub fn from_config_json(json: &str) -> Result<Engine, String> {
        let v: Value = serde_json::from_str(json).map_err(|e| format!("bad config: {e}"))?;
        let cfg = EngineConfig::from_json(&v)?;
        Engine::new(cfg)
    }

    /// Current immutable snapshot.
    pub fn snapshot(&self) -> Snapshot {
        self.tick();
        self.inner.state.lock().unwrap().snap.clone()
    }

    /// Snapshot serialized as JSON.
    pub fn snapshot_json(&self) -> String {
        serde_json::to_string(&self.snapshot()).unwrap_or_else(|_| "{}".into())
    }

    /// Execute a JSON command; returns `{"ok":true}` or `{"ok":false,"error":...}`.
    pub fn command_json(&self, cmd_json: &str) -> String {
        let parsed: Result<Value, _> = serde_json::from_str(cmd_json);
        match parsed {
            Ok(v) => match self.handle_command(&v) {
                Ok(()) => r#"{"ok":true}"#.to_string(),
                Err(e) => serde_json::to_string(&json!({ "ok": false, "error": e }))
                    .unwrap_or_else(|_| r#"{"ok":false,"error":"internal"}"#.into()),
            },
            Err(e) => format!(r#"{{"ok":false,"error":"invalid command json: {e}"}}"#),
        }
    }

    /// Stop background workers.
    pub fn shutdown(&self) {
        let inner = &self.inner;
        // Stop the offer listener.
        let offer = inner.state.lock().unwrap().offer.take();
        if let Some(o) = offer {
            o.stop.store(true, Ordering::SeqCst);
            if let Some(t) = o.thread {
                let _ = t.join();
            }
        }
        // Stop the trusted-receive listener.
        let trusted = inner.state.lock().unwrap().trusted_receive.take();
        if let Some(t) = trusted {
            t.stop.store(true, Ordering::SeqCst);
            if let Some(h) = t.thread {
                let _ = h.join();
            }
        }
        // Ask the session to cancel and stop its data planes.
        let session = inner.state.lock().unwrap().session.take();
        if let Some(s) = session {
            let _ = s.cmd_tx.send(SessionCmd::Cancel);
        }
        // Stop radar.
        if let Some(c) = inner.state.lock().unwrap().radar_stop.take() {
            c.store(true, Ordering::SeqCst);
        }
        // Stop discovery.
        if let Some(mut d) = inner.discovery.lock().unwrap().take() {
            d.stop();
        }
    }
}

// ---------------------------------------------------------------------------
// Snapshot maintenance
// ---------------------------------------------------------------------------

impl EngineInner {
    fn lan_ips(&self) -> Vec<Ipv4Addr> {
        let mut cache = self.lan_cache.lock().unwrap();
        if cache.0.elapsed() >= Duration::from_secs(2) {
            cache.1 = liora_discovery::lan_interfaces()
                .into_iter()
                .map(|i| i.ip)
                .collect();
            cache.0 = Instant::now();
        }
        cache.1.clone()
    }

    /// Refresh derived snapshot fields: offer countdown/expiry/lock, peer list.
    /// Never blocks on a contended offer slot (try_lock).
    fn tick(&self) {
        let mut st = self.state.lock().unwrap();
        let now = Instant::now();

        if st.snap.phase == "offer" {
            if let Some(o) = st.offer.as_ref() {
                let expired = now >= o.deadline;
                let (gone, locked) = match o.slot.try_lock() {
                    Ok(slot) => (slot.offer.is_none(), slot.locked),
                    Err(_) => (false, false),
                };
                // Clone the handles we need so the `st.offer` borrow ends here.
                let stop = o.stop.clone();
                let slot = o.slot.clone();
                let deadline = o.deadline;
                if locked {
                    st.snap.offer_locked = true;
                    if let Some(ov) = st.snap.offer.as_mut() {
                        ov.locked = true;
                        ov.expires_in_ms = 0;
                    }
                    stop.store(true, Ordering::SeqCst);
                    drop(st);
                    self.sync_advert();
                    return;
                }
                if expired {
                    if let Ok(mut s) = slot.try_lock() {
                        s.offer = None;
                    }
                    stop.store(true, Ordering::SeqCst);
                    st.offer = None;
                    st.snap.phase = "idle".into();
                    st.snap.offer = None;
                    st.snap.offer_locked = false;
                    st.snap.local_role = String::new();
                    st.snap.discoverable = false;
                    drop(st);
                    self.sync_advert();
                    return;
                }
                if !gone {
                    if let Some(ov) = st.snap.offer.as_mut() {
                        ov.expires_in_ms =
                            deadline.saturating_duration_since(now).as_millis() as u64;
                    }
                }
                // If `gone` (claimed), the listener thread installs the session
                // shortly; leave the phase as-is.
            }
        }

        let peers: Vec<PeerView> = {
            let map = self.peers.lock().unwrap();
            let mut v: Vec<PeerView> = map
                .values()
                .filter(|p| now.duration_since(p.last_seen) < liora_discovery::PEER_TTL)
                .map(|p| PeerView {
                    id: p.id.clone(),
                    name: p.name.clone(),
                    role: p.role.clone(),
                    offer: p.offer,
                    can_pair: p.can_pair(),
                    caps: p.caps,
                    port: p.port,
                    addresses: p.addresses.iter().map(|a| a.to_string()).collect(),
                    age_secs: now.duration_since(p.last_seen).as_secs(),
                    can_trusted_receive: p.can_trusted_receive(),
                })
                .collect();
            v.sort_by(|a, b| a.name.cmp(&b.name));
            v
        };
        st.snap.peers = peers;

        // Re-advertise when the local network changes so peers learn this
        // device's new address (a Wi-Fi switch or DHCP renewal can move us). The
        // address list is cached (~2 s), so this check is cheap and only fires
        // on an actual change. The first observation only seeds the baseline; an
        // active session's resume/reconnect still runs in its own grace window.
        let current_ips = self.lan_ips();
        if !current_ips.is_empty() && current_ips != st.last_network_ips {
            let first_observation = st.last_network_ips.is_empty();
            st.last_network_ips = current_ips.clone();
            if !first_observation && self.cfg.discovery {
                drop(st);
                self.sync_advert();
                self.activity_push("session", "Local network changed; re-advertising.");
                return;
            }
        }

        // Trusted-receive arming window countdown + auto-disarm.
        if st.snap.trusted_receive.armed {
            if let Some(t) = st.trusted_receive.as_ref() {
                // Persistent ("always receive") mode has no expiry; it only
                // disarms when backgrounded or the network changes (both safety
                // invariants), and re-arms via `maybe_auto_arm` below.
                if (!t.persistent && now >= t.deadline) || !st.foreground {
                    drop(st);
                    self.disarm_trusted_receive("window expired");
                    return;
                }
                // Disarm when the local network changes under the armed window.
                let ips = self.lan_ips();
                if !ips.is_empty() && ips != st.trusted_receive_ips {
                    drop(st);
                    self.disarm_trusted_receive("network changed");
                    return;
                }
            }
            let remaining = st
                .trusted_receive
                .as_ref()
                .filter(|t| !t.persistent)
                .map(|t| t.deadline.saturating_duration_since(now).as_millis() as u64)
                .unwrap_or(0);
            st.snap.trusted_receive.expires_in_ms = remaining;
        }

        // Resume-grace countdown (UI shows "Transfer stopped — connection
        // restored" / countdown while reconnecting).
        if st.snap.reconnecting {
            if let Some(deadline) = st.reconnect_deadline {
                st.snap.reconnect_deadline_ms =
                    deadline.saturating_duration_since(now).as_millis() as u64;
            }
        }
    }

    /// Push one in-memory security activity event (doc 03 §4.11; never
    /// persisted, capped at 20, newest first).
    fn activity_push(&self, kind: &str, detail: &str) {
        let at_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        let mut st = self.state.lock().unwrap();
        st.activity.push_front(SecurityActivityView {
            at_ms,
            kind: kind.to_string(),
            detail: detail.to_string(),
        });
        while st.activity.len() > 20 {
            st.activity.pop_back();
        }
        st.snap.security.activity = st.activity.iter().cloned().collect();
    }

    /// Rebuild the trusted-device snapshot fields and the Security Center view.
    fn refresh_trust_snapshot(&self) {
        // Snapshot the auto-accept set first (cheap clone) so we never hold the
        // auto_accept lock across the trust/state locks.
        let auto_accept = self.auto_accept.lock().unwrap().clone();
        let trust = self.trust.lock().unwrap();
        let mut st = self.state.lock().unwrap();
        st.snap.trusted_devices = trust
            .entries
            .iter()
            .map(|e| TrustedDeviceView {
                id: e.id.clone(),
                alias: e.alias.clone(),
                phrase: e.verification_phrase.clone(),
                fingerprint: e.fingerprint.clone(),
                paired_at_ms: e.paired_at_ms,
                last_seen_ms: e.last_seen_ms,
                protocol_version: e.protocol_version,
                auto_accept: auto_accept.contains(&e.id),
            })
            .collect();
        st.snap.trusted_only = trust.trusted_only;
        st.snap.trust_warning = trust.warning.clone();
        // "Trust this device" is offered only while a QR/CODE peer is pending
        // and not already in the trusted list.
        st.snap.can_trust_peer = st
            .pending_trust
            .as_ref()
            .map(|p| !trust.contains_identity(&p.peer_identity))
            .unwrap_or(false);
        let fingerprint = identity_fingerprint(&self.identity.lock().unwrap().public);
        let layout = st.snap.storage_layout.clone();
        let root = st.snap.download_root.clone();
        let trusted_count = st.snap.trusted_devices.len() as u32;
        let trust_warning = st.snap.trust_warning.clone();
        let trusted_only = st.snap.trusted_only;
        let activity: Vec<SecurityActivityView> = st.activity.iter().cloned().collect();
        st.snap.security = SecurityView {
            protocol_version: PROTOCOL_VERSION,
            suite: "TLS 1.3 · X25519MLKEM768 · Ed25519 + ML-DSA-65".into(),
            trusted_count,
            trusted_only,
            trust_warning,
            identity_fingerprint: fingerprint,
            storage_layout: layout,
            download_root: root,
            in_memory_only: true,
            activity,
        };
    }

    /// Disarm trusted receive (auto-disarm reasons, doc 06 §6.4).
    fn disarm_trusted_receive(&self, _reason: &str) {
        let taken = self.state.lock().unwrap().trusted_receive.take();
        if let Some(t) = taken {
            t.stop.store(true, Ordering::SeqCst);
        }
        let mut st = self.state.lock().unwrap();
        st.snap.trusted_receive = TrustedReceiveView::default();
        drop(st);
        self.refresh_trust_snapshot();
        self.sync_advert();
    }

    /// Record the absolute resume-grace deadline while reconnecting.
    fn reconnect_deadline_set(&self, window: Duration) {
        let mut st = self.state.lock().unwrap();
        st.reconnect_deadline = Some(Instant::now() + window);
    }

    /// Clear the resume-grace deadline once a session is no longer reconnecting.
    fn reconnect_deadline_clear(&self) {
        let mut st = self.state.lock().unwrap();
        st.reconnect_deadline = None;
        st.snap.reconnecting = false;
        st.snap.reconnect_deadline_ms = 0;
    }

    /// Effective receiver root (single-folder mode may override it).
    fn download_root(&self) -> PathBuf {
        self.storage_root.lock().unwrap().clone()
    }

    /// Consume a debug test request to drop the live control connection.
    #[cfg(debug_assertions)]
    fn take_drop_control(&self) -> bool {
        self.drop_control.swap(false, Ordering::SeqCst)
    }

    /// Current storage layout.
    fn layout(&self) -> String {
        self.layout.lock().unwrap().clone()
    }

    /// Update the discovery advertisement to match the current phase.
    ///
    /// While the engine runs with discovery enabled it is always either
    /// advertising an open offer (`pairing`), an active session
    /// (`sending`/`receiving`), or available on the LAN (`available`). Hidden
    /// states (locked offer, or discovery disabled) advertise nothing.
    fn sync_advert(&self) {
        let mut st = self.state.lock().unwrap();
        let advert = if !self.cfg.discovery {
            None
        } else {
            match st.snap.phase.as_str() {
                "offer" if !st.snap.offer_locked => Some(Advert {
                    id: self.disc_id.clone(),
                    name: st.snap.local_alias.clone(),
                    role: "pairing".into(),
                    offer: true,
                    caps: LOCAL_CAPS,
                    port: st.offer.as_ref().map(|o| o.port).unwrap_or(0),
                    addresses: self.lan_ips(),
                }),
                "offer" => None,
                p if is_session_active(p) => Some(Advert {
                    id: self.disc_id.clone(),
                    name: st.snap.local_alias.clone(),
                    role: if st.snap.local_role == "sender" {
                        "sending".into()
                    } else {
                        "receiving".into()
                    },
                    offer: false,
                    caps: LOCAL_CAPS,
                    port: 0,
                    addresses: self.lan_ips(),
                }),
                // Armed trusted receive: advertise `receiving` with the control
                // listener port so trusted devices can reconnect (doc 06 §6.4).
                _ if st.snap.trusted_receive.armed => Some(Advert {
                    id: self.disc_id.clone(),
                    name: st.snap.local_alias.clone(),
                    role: "receiving".into(),
                    offer: false,
                    caps: LOCAL_CAPS,
                    port: st.snap.trusted_receive.port,
                    addresses: self.lan_ips(),
                }),
                _ => Some(Advert {
                    id: self.disc_id.clone(),
                    name: st.snap.local_alias.clone(),
                    role: "available".into(),
                    offer: false,
                    caps: LOCAL_CAPS,
                    port: 0,
                    addresses: self.lan_ips(),
                }),
            }
        };
        st.snap.discoverable = advert.is_some();
        drop(st);
        *self.advert.lock().unwrap() = advert;
    }
}

impl Engine {
    fn tick(&self) {
        self.inner.tick();
        self.maybe_auto_arm_trusted_receive();
    }

    /// Keep trusted receive ready when "always receive" is on: arm it (without
    /// an expiry) while the app is foregrounded and idle. This re-arms after a
    /// session ends, a network change, or a foreground resume. Manifest
    /// approval still gates every transfer, and an empty or corrupt trust store
    /// fails closed (no listener).
    fn maybe_auto_arm_trusted_receive(&self) {
        if !self.inner.trusted_receive_always.load(Ordering::Relaxed) {
            return;
        }
        let should = {
            let st = self.inner.state.lock().unwrap();
            st.foreground && !st.snap.trusted_receive.armed && st.snap.phase == "idle"
        };
        if !should {
            return;
        }
        {
            let trust = self.inner.trust.lock().unwrap();
            if trust.warning.is_some() || trust.entries.is_empty() {
                return;
            }
        }
        // `arm_trusted_receive` re-checks session/offer state and re-locks.
        let _ = self.arm_trusted_receive(true);
    }

    fn phase(&self) -> String {
        self.inner.state.lock().unwrap().snap.phase.clone()
    }
}

// ---------------------------------------------------------------------------
// Command dispatch
// ---------------------------------------------------------------------------

impl Engine {
    fn handle_command(&self, v: &Value) -> Result<(), String> {
        let cmd = v.get("cmd").and_then(Value::as_str).unwrap_or("");
        self.tick();
        match cmd {
            "set_alias" => self.cmd_set_alias(v),
            "add_outgoing" => self.cmd_add_outgoing(v),
            "clear_outgoing" => self.cmd_clear_outgoing(),
            "start_offer" => self.cmd_start_offer(v),
            "cancel_offer" => self.cmd_cancel_offer(),
            "join_qr" => self.cmd_join_qr(v),
            "join_code" => self.cmd_join_code(v),
            "accept_manifest" => self.cmd_accept_manifest(),
            "decline_manifest" => self.cmd_decline_manifest(),
            "pause_transfer" => self.cmd_pause_transfer(),
            "resume_transfer" => self.cmd_resume_transfer(),
            "cancel_session" => self.cmd_cancel_session(),
            "dismiss_result" => self.cmd_dismiss_result(),
            "radar_scan" => start_radar(self.inner.clone()),
            "set_foreground" => self.cmd_set_foreground(v),
            "trust_peer" => self.cmd_trust_peer(),
            "forget_peer" => self.cmd_forget_peer(v),
            "set_trusted_only" => self.cmd_set_trusted_only(v),
            "arm_trusted_receive" => self.cmd_arm_trusted_receive(),
            "stop_trusted_receive" => self.cmd_stop_trusted_receive(),
            "set_trusted_receive_always" => self.cmd_set_trusted_receive_always(v),
            "set_device_auto_accept" => self.cmd_set_device_auto_accept(v),
            "join_trusted" => self.cmd_join_trusted(v),
            "reset_identity" => self.cmd_reset_identity(),
            "set_storage" => self.cmd_set_storage(v),
            "set_bandwidth_limit" => self.cmd_set_bandwidth_limit(v),
            "disconnect_all" => self.cmd_disconnect_all(),
            #[cfg(debug_assertions)]
            "debug_drop_control" => {
                self.inner.drop_control.store(true, Ordering::SeqCst);
                Ok(())
            }
            other => Err(format!("unknown command: {other}")),
        }
    }

    fn cmd_set_alias(&self, v: &Value) -> Result<(), String> {
        let alias = v.get("alias").and_then(Value::as_str).unwrap_or("");
        let alias: String = alias.chars().filter(|c| !c.is_control()).take(48).collect();
        let alias = alias.trim().to_string();
        if alias.is_empty() {
            return Err("Alias cannot be empty.".into());
        }
        let mut st = self.inner.state.lock().unwrap();
        st.snap.local_alias = alias;
        drop(st);
        self.inner.sync_advert();
        Ok(())
    }

    fn cmd_add_outgoing(&self, v: &Value) -> Result<(), String> {
        let mut paths = Vec::new();
        if let Some(arr) = v.get("paths").and_then(Value::as_array) {
            for p in arr {
                if let Some(s) = p.as_str() {
                    paths.push(PathBuf::from(s));
                }
            }
        }
        if paths.is_empty() {
            return self.cmd_clear_outgoing();
        }
        let manifest = transfer::build_from_paths(&paths).map_err(|e| e.to_string())?;
        let mut st = self.inner.state.lock().unwrap();
        st.outgoing = Some(manifest.clone());
        st.snap.outgoing = manifest
            .files
            .iter()
            .map(|f| OutgoingFileView {
                name: workers::file_name(&f.relative_path).to_string(),
                size: f.size,
            })
            .collect();
        st.snap.outgoing_bytes = manifest.begin.total_bytes;
        Ok(())
    }

    fn cmd_clear_outgoing(&self) -> Result<(), String> {
        let mut st = self.inner.state.lock().unwrap();
        st.outgoing = None;
        st.snap.outgoing = Vec::new();
        st.snap.outgoing_bytes = 0;
        Ok(())
    }

    fn cmd_start_offer(&self, v: &Value) -> Result<(), String> {
        let role = v.get("role").and_then(Value::as_str).unwrap_or("");
        if role != "sender" && role != "receiver" {
            return Err("role must be 'sender' or 'receiver'".into());
        }
        if self.inner.trust.lock().unwrap().trusted_only {
            return Err("Trusted-only mode is on. Turn it off to pair with a new device.".into());
        }
        let phase = self.phase();
        if is_session_active(&phase) {
            return Err("A session is already active.".into());
        }
        if role == "sender" {
            let st = self.inner.state.lock().unwrap();
            if st.outgoing.is_none() {
                return Err("Choose at least one file before creating a sender offer.".into());
            }
        }
        // Opening a pairing offer disarms armed trusted receive (doc 06 §6.4).
        if self.inner.state.lock().unwrap().snap.trusted_receive.armed {
            self.inner.disarm_trusted_receive("pairing offer opened");
        }
        self.start_offer(role)
    }

    fn start_offer(&self, role: &str) -> Result<(), String> {
        let inner = &self.inner;
        self.revoke_offer();

        let cert = tls::generate_ephemeral_cert().map_err(|e| e.to_string())?;
        let cert_hash = cert.spki_sha256;
        let server_cfg =
            tls::server_config(&cert, liora_crypto::ALPN_CTRL).map_err(|e| e.to_string())?;
        let listener = TcpListener::bind(("0.0.0.0", inner.cfg.listen_port))
            .map_err(|e| format!("control listener: {e}"))?;
        let port = listener.local_addr().map_err(|e| e.to_string())?.port();

        let offer_id = liora_crypto::rng::bytes::<16>().map_err(|e| e.to_string())?;
        let code = codec::generate().map_err(|e| e.to_string())?;
        let secret = liora_crypto::rng::bytes::<32>().map_err(|e| e.to_string())?;

        let hosts: Vec<Ipv4Addr> = {
            let ips = inner.lan_ips();
            if ips.is_empty() && inner.cfg.allow_loopback_join {
                vec![Ipv4Addr::LOCALHOST]
            } else {
                ips
            }
        };
        let host_role = if role == "receiver" {
            HostRole::Receiver
        } else {
            HostRole::Sender
        };
        let mut uri_secret = secret;
        let uri = PairUri {
            offer_id,
            role: host_role,
            hosts: hosts.iter().map(|h| IpAddr::V4(*h)).collect(),
            port,
            cert_spki_sha256: cert_hash,
            secret: uri_secret,
            capabilities: LOCAL_CAPS,
        };
        let uri_str = qr::build(&uri);
        let code_display = codec::display(&code);
        let host_strings: Vec<String> = hosts.iter().map(|h| h.to_string()).collect();
        uri_secret.zeroize();

        let slot = Arc::new(Mutex::new(OfferSlot {
            offer: Some(Offer {
                id: offer_id,
                role: host_role.to_u8(),
                code,
                secret: uri.secret,
                cert: cert.clone(),
                server_cfg: server_cfg.clone(),
                expires: Instant::now() + OFFER_TTL,
                port,
            }),
            failures: 0,
            locked: false,
        }));
        let stop = Arc::new(AtomicBool::new(false));
        let thread = std::thread::Builder::new()
            .name("liora-offer".into())
            .spawn({
                let inner2 = inner.clone();
                let slot2 = slot.clone();
                let stop2 = stop.clone();
                move || offer_listener_thread(inner2, slot2, stop2, listener, server_cfg, cert_hash)
            })
            .map_err(|e| e.to_string())?;

        let mut st = inner.state.lock().unwrap();
        st.snap.phase = "offer".into();
        st.snap.local_role = role.to_string();
        st.snap.offer = Some(OfferView {
            uri: uri_str,
            code: code_display,
            expires_in_ms: OFFER_TTL.as_millis() as u64,
            role: role.to_string(),
            port,
            hosts: host_strings,
            locked: false,
        });
        st.snap.offer_locked = false;
        st.snap.result = None;
        st.snap.error = None;
        st.snap.manifest = None;
        st.snap.progress = None;
        st.snap.peer_alias = None;
        st.snap.peer_fingerprint = None;
        st.snap.phrase = None;
        st.snap.mode = None;
        st.snap.session_id_short = None;
        st.snap.discoverable = inner.cfg.discovery;
        st.offer = Some(OfferRuntime {
            slot,
            deadline: Instant::now() + OFFER_TTL,
            port,
            stop: stop.clone(),
            thread: Some(thread),
        });
        drop(st);
        inner.sync_advert();
        Ok(())
    }

    fn revoke_offer(&self) {
        let inner = &self.inner;
        let offer = inner.state.lock().unwrap().offer.take();
        if let Some(o) = offer {
            o.stop.store(true, Ordering::SeqCst);
            if let Ok(mut slot) = o.slot.try_lock() {
                slot.offer = None;
            }
            if let Some(t) = o.thread {
                let _ = t.join();
            }
        }
    }

    fn cmd_cancel_offer(&self) -> Result<(), String> {
        let phase = self.phase();
        if is_session_active(&phase) && phase != "offer" {
            return Err("A session is already active.".into());
        }
        self.revoke_offer();
        let mut st = self.inner.state.lock().unwrap();
        if st.snap.phase == "offer" {
            st.snap.phase = "idle".into();
            st.snap.offer = None;
            st.snap.offer_locked = false;
            st.snap.local_role = String::new();
            st.snap.discoverable = false;
        }
        drop(st);
        self.inner.sync_advert();
        Ok(())
    }

    fn cmd_join_qr(&self, v: &Value) -> Result<(), String> {
        let uri_raw = v.get("uri").and_then(Value::as_str).unwrap_or("");
        if self.inner.trust.lock().unwrap().trusted_only {
            return Err("Trusted-only mode is on. Turn it off to pair with a new device.".into());
        }
        let phase = self.phase();
        if is_session_active(&phase) {
            return Err("A session is already active.".into());
        }
        let mut uri = qr::parse(uri_raw.trim()).map_err(|e| e.to_string())?;
        if uri.role == HostRole::Receiver {
            let st = self.inner.state.lock().unwrap();
            if st.outgoing.is_none() {
                return Err("Choose at least one file before pairing.".into());
            }
        }
        self.revoke_offer();
        let identity = self.inner.identity.lock().unwrap().clone();
        let allow_loopback = self.inner.cfg.allow_loopback_join;
        self.begin_join(move || {
            let r = handshake::join_qr(&uri, &identity, allow_loopback);
            uri.secret.zeroize();
            r.map_err(|e: JoinError| e.to_string())
        })
    }

    fn cmd_join_code(&self, v: &Value) -> Result<(), String> {
        let code_raw = v.get("code").and_then(Value::as_str).unwrap_or("");
        let host_role = v.get("host_role").and_then(Value::as_str).unwrap_or("");
        let offer_role = match host_role {
            "receiver" => ROLE_HOST_RECEIVER,
            "sender" => ROLE_HOST_SENDER,
            _ => return Err("host_role must be 'receiver' or 'sender'".into()),
        };
        if self.inner.trust.lock().unwrap().trusted_only {
            return Err("Trusted-only mode is on. Turn it off to pair with a new device.".into());
        }
        let phase = self.phase();
        if is_session_active(&phase) {
            return Err("A session is already active.".into());
        }
        let norm =
            codec::normalize(code_raw).map_err(|_| "code didn't work or is no longer valid")?;
        let code_str = String::from_utf8_lossy(&norm).into_owned();
        if offer_role == ROLE_HOST_RECEIVER {
            let st = self.inner.state.lock().unwrap();
            if st.outgoing.is_none() {
                return Err("Choose at least one file before pairing.".into());
            }
        }
        let targets: Vec<(Ipv4Addr, u16)> =
            if let Some(arr) = v.get("targets").and_then(Value::as_array) {
                let mut t = Vec::new();
                for item in arr {
                    let host = item.get("host").and_then(Value::as_str).unwrap_or("");
                    let port = item.get("port").and_then(Value::as_u64).unwrap_or(0) as u16;
                    if let Ok(ip) = host.parse::<Ipv4Addr>() {
                        if port != 0 {
                            t.push((ip, port));
                        }
                    }
                }
                t
            } else {
                // Discovery refreshes every 2 s and the host only advertises
                // its pairing port once the offer is open. If the user types
                // the code before that response arrives, give discovery a
                // short grace period instead of failing immediately.
                let deadline = Instant::now() + Duration::from_millis(2500);
                loop {
                    let found: Vec<(Ipv4Addr, u16)> = {
                        let map = self.inner.peers.lock().unwrap();
                        map.values()
                            .filter(|p| p.can_pair())
                            .flat_map(|p| p.addresses.iter().map(move |a| (*a, p.port)))
                            .collect()
                    };
                    if !found.is_empty() || Instant::now() >= deadline {
                        break found;
                    }
                    std::thread::sleep(Duration::from_millis(100));
                }
            };
        if targets.is_empty() {
            return Err("couldn't reach that device".into());
        }
        self.revoke_offer();
        let identity = self.inner.identity.lock().unwrap().clone();
        let allow_loopback = self.inner.cfg.allow_loopback_join;
        self.begin_join(move || {
            handshake::join_code(&code_str, offer_role, &targets, &identity, allow_loopback)
                .map_err(|e: JoinError| e.to_string())
        })
    }

    /// Run a (blocking) join handshake and install the resulting session.
    fn begin_join<F>(&self, join: F) -> Result<(), String>
    where
        F: FnOnce() -> Result<SessionInfo, String>,
    {
        {
            let mut st = self.inner.state.lock().unwrap();
            st.snap.phase = "connecting".into();
            st.snap.error = None;
            st.snap.result = None;
            st.snap.manifest = None;
            st.snap.progress = None;
            st.snap.discoverable = false;
        }
        self.inner.sync_advert();
        match join() {
            Ok(info) => {
                start_session_thread(&self.inner, info)?;
                Ok(())
            }
            Err(e) => {
                let mut st = self.inner.state.lock().unwrap();
                st.snap.phase = "idle".into();
                st.snap.local_role = String::new();
                st.snap.error = Some(e.clone());
                drop(st);
                self.inner.sync_advert();
                Err(e)
            }
        }
    }

    fn session_cmd(&self, _cmd: SessionCmd) -> Result<Sender<SessionCmd>, String> {
        let st = self.inner.state.lock().unwrap();
        match &st.session {
            Some(s) => Ok(s.cmd_tx.clone()),
            None => Err("No active session.".into()),
        }
    }

    fn cmd_accept_manifest(&self) -> Result<(), String> {
        if self.phase() != "manifest_review" {
            edbg!("accept_manifest rejected: phase={}", self.phase());
            return Err("No manifest is waiting for review".into());
        }
        // Disk-space preflight (fail-open when free space is unknown): refuse a
        // manifest the destination plainly cannot hold, before any data moves.
        let needed = {
            let st = self.inner.state.lock().unwrap();
            st.snap
                .manifest
                .as_ref()
                .map(|m| m.total_bytes)
                .unwrap_or(0)
        };
        if let Err(e) = check_disk_space(&self.inner, needed) {
            edbg!("accept_manifest rejected: {e}");
            return Err(e);
        }
        let tx = self.session_cmd(SessionCmd::Accept)?;
        let _ = tx.send(SessionCmd::Accept);
        edbg!("accept_manifest: queued Accept");
        Ok(())
    }

    fn cmd_decline_manifest(&self) -> Result<(), String> {
        if self.phase() != "manifest_review" {
            return Err("No manifest is waiting for review".into());
        }
        let tx = self.session_cmd(SessionCmd::Decline)?;
        let _ = tx.send(SessionCmd::Decline);
        Ok(())
    }

    fn cmd_pause_transfer(&self) -> Result<(), String> {
        let phase = self.phase();
        if phase == "paused" {
            return Ok(());
        }
        if phase != "transferring" && phase != "preparing" {
            return Err("No transfer in progress to pause".into());
        }
        let tx = self.session_cmd(SessionCmd::Pause)?;
        let _ = tx.send(SessionCmd::Pause);
        Ok(())
    }

    fn cmd_resume_transfer(&self) -> Result<(), String> {
        if self.phase() != "paused" {
            return Err("The transfer is not paused".into());
        }
        let tx = self.session_cmd(SessionCmd::Resume)?;
        let _ = tx.send(SessionCmd::Resume);
        Ok(())
    }

    fn cmd_cancel_session(&self) -> Result<(), String> {
        let phase = self.phase();
        if is_terminal(&phase) || phase == "idle" || phase == "offer" {
            return Err("No active session to cancel".into());
        }
        let tx = self.session_cmd(SessionCmd::Cancel)?;
        let _ = tx.send(SessionCmd::Cancel);
        Ok(())
    }

    fn cmd_dismiss_result(&self) -> Result<(), String> {
        let phase = self.phase();
        if is_session_active(&phase) {
            return Err("A session is still active".into());
        }
        let mut st = self.inner.state.lock().unwrap();
        st.snap.phase = "idle".into();
        st.snap.result = None;
        st.snap.manifest = None;
        st.snap.progress = None;
        st.snap.error = None;
        st.snap.peer_alias = None;
        st.snap.peer_fingerprint = None;
        st.snap.phrase = None;
        st.snap.mode = None;
        st.snap.session_id_short = None;
        st.snap.local_role = String::new();
        st.snap.offer = None;
        st.snap.offer_locked = false;
        st.snap.discoverable = false;
        drop(st);
        self.inner.sync_advert();
        Ok(())
    }

    // -----------------------------------------------------------------------
    // Trusted devices / trusted-only / trusted receive (doc 06 §6.4, 03 §4.11)
    // -----------------------------------------------------------------------

    /// App foreground/background signal. Leaving the foreground disarms
    /// trusted receive (auto-disarm rule, doc 06 §6.4).
    fn cmd_set_foreground(&self, v: &Value) -> Result<(), String> {
        let active = v.get("active").and_then(Value::as_bool).unwrap_or(true);
        let was = {
            let mut st = self.inner.state.lock().unwrap();
            st.foreground = active;
            !active && st.snap.trusted_receive.armed
        };
        if was {
            self.inner.disarm_trusted_receive("app backgrounded");
        }
        Ok(())
    }

    /// Explicit opt-in to trust the current session's peer (QR/CODE only).
    fn cmd_trust_peer(&self) -> Result<(), String> {
        let pending = {
            let st = self.inner.state.lock().unwrap();
            st.pending_trust.clone()
        };
        let Some(pending) = pending else {
            return Err("No device is waiting to be trusted.".into());
        };
        if pending.mode != MODE_QR && pending.mode != MODE_CODE {
            return Err("This device is already trusted.".into());
        }
        let entry = TrustStore::entry_from_identity(
            &pending.peer_identity,
            &pending.alias,
            &pending.phrase,
            PROTOCOL_VERSION,
        );
        let added = {
            let mut trust = self.inner.trust.lock().unwrap();
            let created = trust.add(entry);
            trust.save(&self.inner.cfg.data_dir).map_err(|e| e)?;
            created
        };
        self.inner.activity_push(
            "trust",
            if added {
                "A device was added to your trusted list."
            } else {
                "A trusted device was refreshed."
            },
        );
        self.inner.refresh_trust_snapshot();
        Ok(())
    }

    /// Forget a trusted device. Disarms trusted receive and ends any active
    /// session with that device (`GoAway{SESSION_ENDED}`).
    fn cmd_forget_peer(&self, v: &Value) -> Result<(), String> {
        let id = v.get("id").and_then(Value::as_str).unwrap_or("");
        if id.is_empty() {
            return Err("Missing device id.".into());
        }
        let removed = {
            let mut trust = self.inner.trust.lock().unwrap();
            let entry = trust.forget(id);
            if entry.is_some() {
                trust.save(&self.inner.cfg.data_dir).map_err(|e| e)?;
            }
            entry
        };
        let Some(entry) = removed else {
            return Err("That device is not in your trusted list.".into());
        };
        // Clean up any auto-accept opt-in for the forgotten device so a stale
        // id never lingers in settings.
        {
            let mut set = self.inner.auto_accept.lock().unwrap();
            set.remove(id);
        }
        {
            let mut s = load_settings(&self.inner.cfg.data_dir);
            if s.auto_accept_device_ids.iter().any(|x| x.as_str() == id) {
                s.auto_accept_device_ids.retain(|x| x.as_str() != id);
                let _ = write_settings_file(&self.inner.cfg.data_dir, &s);
            }
        }
        self.inner.activity_push(
            "trust",
            &format!("{} was removed from your trusted list.", entry.alias),
        );
        // Forgeting a device disarms armed trusted receive (doc 06 §6.4).
        if self.inner.state.lock().unwrap().snap.trusted_receive.armed {
            self.inner.disarm_trusted_receive("device forgotten");
        }
        // End any active session whose peer matches the forgotten identity.
        let cmd_tx = self
            .inner
            .state
            .lock()
            .unwrap()
            .session
            .as_ref()
            .map(|s| s.cmd_tx.clone());
        if let Some(tx) = cmd_tx {
            let _ = tx.send(SessionCmd::Revoke);
        }
        self.inner.refresh_trust_snapshot();
        Ok(())
    }

    /// Toggle trusted-only mode. Enabling revokes any open pairing offer.
    fn cmd_set_trusted_only(&self, v: &Value) -> Result<(), String> {
        let enabled = v.get("enabled").and_then(Value::as_bool).unwrap_or(false);
        {
            let mut trust = self.inner.trust.lock().unwrap();
            if trust.trusted_only != enabled {
                trust.trusted_only = enabled;
                trust.save(&self.inner.cfg.data_dir).map_err(|e| e)?;
            }
        }
        self.inner.activity_push(
            "trust",
            if enabled {
                "Trusted-only mode was turned on."
            } else {
                "Trusted-only mode was turned off."
            },
        );
        if enabled {
            // Enabling revokes any open offer (UI confirms first).
            self.revoke_offer();
            let mut st = self.inner.state.lock().unwrap();
            if st.snap.phase == "offer" {
                st.snap.phase = "idle".into();
                st.snap.offer = None;
                st.snap.offer_locked = false;
                st.snap.local_role = String::new();
                st.snap.discoverable = false;
            }
            drop(st);
        }
        self.inner.refresh_trust_snapshot();
        self.inner.sync_advert();
        Ok(())
    }

    /// Arm trusted receive for up to 5 minutes (doc 06 §6.4).
    fn cmd_arm_trusted_receive(&self) -> Result<(), String> {
        self.arm_trusted_receive(false)
    }

    /// Arm the trusted-receive listener. `persistent` arms it without an expiry
    /// (the "always receive" mode); the 5-minute window is the manual default.
    /// Manifest approval still gates every transfer in both modes.
    fn arm_trusted_receive(&self, persistent: bool) -> Result<(), String> {
        let phase = self.phase();
        if is_session_active(&phase) && phase != "offer" {
            return Err("A session is already active.".into());
        }
        let trusted_count = {
            let trust = self.inner.trust.lock().unwrap();
            if trust.warning.is_some() {
                return Err(
                    "The trusted-device list failed its integrity check. Re-pair a device first."
                        .into(),
                );
            }
            trust.entries.len()
        };
        if trusted_count == 0 {
            return Err("Trust a device before arming trusted receive.".into());
        }
        // Arming closes any open pairing offer (only one at a time).
        self.revoke_offer();
        let cert = tls::generate_ephemeral_cert().map_err(|e| e.to_string())?;
        let cert_hash = cert.spki_sha256;
        let server_cfg =
            tls::server_config(&cert, liora_crypto::ALPN_CTRL).map_err(|e| e.to_string())?;
        let listener = TcpListener::bind(("0.0.0.0", 0)).map_err(|e| e.to_string())?;
        let port = listener.local_addr().map_err(|e| e.to_string())?.port();
        let ips = self.inner.lan_ips();
        let stop = Arc::new(AtomicBool::new(false));
        let thread = std::thread::Builder::new()
            .name("liora-trusted-rx".into())
            .spawn({
                let inner2 = self.inner.clone();
                let stop2 = stop.clone();
                move || {
                    trusted_receive_listener_thread(inner2, stop2, listener, server_cfg, cert_hash)
                }
            })
            .map_err(|e| e.to_string())?;
        {
            let mut st = self.inner.state.lock().unwrap();
            st.snap.phase = "idle".into();
            st.snap.offer = None;
            st.snap.offer_locked = false;
            st.snap.local_role = String::new();
            st.snap.trusted_receive = TrustedReceiveView {
                armed: true,
                // Persistent mode shows no countdown; the UI reads `persistent`.
                expires_in_ms: if persistent {
                    0
                } else {
                    TRUSTED_RECEIVE_WINDOW.as_millis() as u64
                },
                port,
                persistent,
            };
            st.trusted_receive = Some(TrustedReceiveRuntime {
                // Deadline is only enforced for the manual window; `tick` skips
                // it when `persistent`.
                deadline: Instant::now() + TRUSTED_RECEIVE_WINDOW,
                port,
                stop: stop.clone(),
                thread: Some(thread),
                persistent,
            });
            st.trusted_receive_ips = ips;
            st.snap.discoverable = self.inner.cfg.discovery;
        }
        self.inner.activity_push(
            "session",
            if persistent {
                "Trusted receive is on (always ready)."
            } else {
                "Trusted receive was armed."
            },
        );
        self.inner.refresh_trust_snapshot();
        self.inner.sync_advert();
        Ok(())
    }

    /// Toggle "always receive from trusted devices" (persisted). When enabled
    /// the listener is armed without an expiry and re-arms itself while the app
    /// is foregrounded; when disabled an armed persistent listener is disarmed.
    fn cmd_set_trusted_receive_always(&self, v: &Value) -> Result<(), String> {
        let enabled = v
            .get("enabled")
            .and_then(Value::as_bool)
            .ok_or("enabled must be a boolean")?;
        // Persist (read-modify-write preserves the other settings).
        let mut s = load_settings(&self.inner.cfg.data_dir);
        s.trusted_receive_always = enabled;
        write_settings_file(&self.inner.cfg.data_dir, &s)?;
        self.inner
            .trusted_receive_always
            .store(enabled, Ordering::Relaxed);
        {
            let mut st = self.inner.state.lock().unwrap();
            st.snap.trusted_receive_always = enabled;
        }
        if enabled {
            // Arm now if conditions allow; `tick` re-arms after sessions/etc.
            let _ = self.arm_trusted_receive(true);
            self.inner.activity_push(
                "session",
                "Always-receive from trusted devices was turned on.",
            );
        } else {
            let was_persistent = self
                .inner
                .state
                .lock()
                .unwrap()
                .trusted_receive
                .as_ref()
                .map(|t| t.persistent)
                .unwrap_or(false);
            if was_persistent {
                self.inner
                    .disarm_trusted_receive("always-receive turned off");
            }
            self.inner.activity_push(
                "session",
                "Always-receive from trusted devices was turned off.",
            );
        }
        Ok(())
    }

    /// Opt a trusted device in/out of automatic file acceptance. When enabled,
    /// that device's incoming transfers are accepted without the per-transfer
    /// Approve tap (the manifest is still validated and the dangerous-content
    /// gate still runs). Stored in settings.json, never in the integrity-tagged
    /// trust store, so existing trusted-device lists are never invalidated.
    fn cmd_set_device_auto_accept(&self, v: &Value) -> Result<(), String> {
        let device_id = v
            .get("device_id")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string();
        if device_id.is_empty() {
            return Err("device_id is required".into());
        }
        let enabled = v
            .get("enabled")
            .and_then(Value::as_bool)
            .ok_or("enabled must be a boolean")?;
        // Only devices already on the trusted list can be auto-accepted.
        let alias = {
            let trust = self.inner.trust.lock().unwrap();
            match trust.find_id(&device_id) {
                Some(e) => e.alias.clone(),
                None => return Err("That device is not in your trusted list.".into()),
            }
        };
        {
            let mut set = self.inner.auto_accept.lock().unwrap();
            if enabled {
                set.insert(device_id.clone());
            } else {
                set.remove(&device_id);
            }
        }
        {
            // Persist (read-modify-write preserves the other settings).
            let mut s = load_settings(&self.inner.cfg.data_dir);
            s.auto_accept_device_ids.retain(|id| id != &device_id);
            if enabled {
                s.auto_accept_device_ids.push(device_id.clone());
            }
            write_settings_file(&self.inner.cfg.data_dir, &s)?;
        }
        self.inner.refresh_trust_snapshot();
        let detail = if enabled {
            format!("Auto-accept turned ON for {alias} — its files arrive without a tap.")
        } else {
            format!("Auto-accept turned OFF for {alias}.")
        };
        self.inner.activity_push("trust", &detail);
        Ok(())
    }

    /// Stop armed trusted receive. In always-receive mode this also turns the
    /// mode off (otherwise `tick` would immediately re-arm it).
    fn cmd_stop_trusted_receive(&self) -> Result<(), String> {
        if !self.inner.state.lock().unwrap().snap.trusted_receive.armed {
            return Err("Trusted receive is not armed.".into());
        }
        let was_persistent = self
            .inner
            .state
            .lock()
            .unwrap()
            .trusted_receive
            .as_ref()
            .map(|t| t.persistent)
            .unwrap_or(false);
        if was_persistent {
            // User intent is to stop, so clear the persisted mode too.
            let mut s = load_settings(&self.inner.cfg.data_dir);
            s.trusted_receive_always = false;
            let _ = write_settings_file(&self.inner.cfg.data_dir, &s);
            self.inner
                .trusted_receive_always
                .store(false, Ordering::Relaxed);
            let mut st = self.inner.state.lock().unwrap();
            st.snap.trusted_receive_always = false;
        }
        self.inner.disarm_trusted_receive("user stopped");
        self.inner
            .activity_push("session", "Trusted receive was stopped.");
        Ok(())
    }

    /// Connect to a device that is armed for trusted receive (TRUSTED mode).
    fn cmd_join_trusted(&self, v: &Value) -> Result<(), String> {
        let phase = self.phase();
        if is_session_active(&phase) {
            return Err("A session is already active.".into());
        }
        let trust = self.inner.trust.lock().unwrap();
        if trust.warning.is_some() {
            return Err("The trusted-device list failed its integrity check.".into());
        }
        if trust.entries.is_empty() {
            return Err("No trusted devices yet.".into());
        }
        drop(trust);
        let st = self.inner.state.lock().unwrap();
        if st.outgoing.is_none() {
            return Err("Choose at least one file before connecting.".into());
        }
        drop(st);
        // Explicit targets, else every discovered armed trusted peer.
        let mut targets: Vec<(Ipv4Addr, u16)> = Vec::new();
        if let Some(arr) = v.get("targets").and_then(Value::as_array) {
            for item in arr {
                let host = item.get("host").and_then(Value::as_str).unwrap_or("");
                let port = item.get("port").and_then(Value::as_u64).unwrap_or(0) as u16;
                if let Ok(ip) = host.parse::<Ipv4Addr>() {
                    if port != 0 {
                        targets.push((ip, port));
                    }
                }
            }
        }
        if targets.is_empty() {
            let map = self.inner.peers.lock().unwrap();
            for p in map.values() {
                if p.can_trusted_receive() {
                    for a in &p.addresses {
                        targets.push((*a, p.port));
                    }
                }
            }
        }
        if targets.is_empty() {
            return Err("No trusted device is reachable right now.".into());
        }
        self.revoke_offer();
        let identity = self.inner.identity.lock().unwrap().clone();
        let allow_loopback = self.inner.cfg.allow_loopback_join;
        let trust_snapshot = {
            let t = self.inner.trust.lock().unwrap();
            // TrustStore is not Clone; snapshot the entries we need by
            // re-loading is overkill, so build a lightweight lookup copy.
            TrustLookup::from_store(&t)
        };
        self.begin_join(move || {
            handshake::join_trusted_lookup(&targets, &identity, &trust_snapshot, allow_loopback)
                .map_err(|e: JoinError| e.to_string())
        })
    }

    /// Reset this device's identity (Security Center danger zone). Forgets all
    /// trusted devices and ends any active session.
    fn cmd_reset_identity(&self) -> Result<(), String> {
        // End any active session first.
        let cmd_tx = self
            .inner
            .state
            .lock()
            .unwrap()
            .session
            .as_ref()
            .map(|s| s.cmd_tx.clone());
        if let Some(tx) = cmd_tx {
            let _ = tx.send(SessionCmd::Revoke);
        }
        if self.inner.state.lock().unwrap().snap.trusted_receive.armed {
            self.inner.disarm_trusted_receive("identity reset");
        }
        self.revoke_offer();
        let _ = std::fs::remove_file(self.inner.cfg.data_dir.join("identity.bin"));
        let identity = DeviceIdentity::load_or_create(&self.inner.cfg.data_dir)?;
        *self.inner.identity.lock().unwrap() = Arc::new(identity);
        {
            let mut trust = self.inner.trust.lock().unwrap();
            trust.entries.clear();
            trust.trusted_only = false;
            trust.warning = None;
            let _ = trust.save(&self.inner.cfg.data_dir);
        }
        let mut st = self.inner.state.lock().unwrap();
        if st.snap.phase == "offer" {
            st.snap.phase = "idle".into();
            st.snap.offer = None;
            st.snap.local_role = String::new();
            st.snap.discoverable = false;
        }
        drop(st);
        self.inner
            .activity_push("session", "This device's identity was reset.");
        self.inner.refresh_trust_snapshot();
        self.inner.sync_advert();
        Ok(())
    }

    /// Change the receiver storage layout (doc 08 §3.3). In single-folder mode
    /// the user picks the root `R`; files land under `R/<Category>/...` with no
    /// extra Liora level.
    fn cmd_set_storage(&self, v: &Value) -> Result<(), String> {
        let layout = v.get("layout").and_then(Value::as_str).unwrap_or("");
        if !is_known_layout(layout) {
            return Err("layout must be 'categories', 'single_folder' or 'as_shared'".into());
        }
        let phase = self.phase();
        if is_session_active(&phase) && phase != "offer" {
            return Err("A session is already active.".into());
        }
        if let Some(root) = v
            .get("root")
            .and_then(Value::as_str)
            .filter(|r| !r.is_empty())
        {
            let path = PathBuf::from(root);
            std::fs::create_dir_all(&path).map_err(|e| format!("storage root: {e}"))?;
            *self.inner.storage_root.lock().unwrap() = path;
        }
        {
            let mut cur = self.inner.layout.lock().unwrap();
            *cur = layout.to_string();
        }
        let bandwidth = self.inner.bandwidth.load(Ordering::Relaxed);
        let root = self.inner.download_root();
        save_settings(
            &self.inner.cfg.data_dir,
            layout,
            bandwidth,
            &root.display().to_string(),
        )?;
        let mut st = self.inner.state.lock().unwrap();
        st.snap.storage_layout = layout.to_string();
        st.snap.download_root = root.display().to_string();
        drop(st);
        self.inner
            .activity_push("session", "Storage layout was changed.");
        self.inner.refresh_trust_snapshot();
        Ok(())
    }

    /// Cap (or clear) the sender bandwidth. `bytes_per_sec` is a u64; `0` means
    /// unlimited. Applied live to any active sender and persisted to settings.
    fn cmd_set_bandwidth_limit(&self, v: &Value) -> Result<(), String> {
        let Some(bps) = v.get("bytes_per_sec").and_then(Value::as_u64) else {
            return Err("bytes_per_sec must be a non-negative integer".into());
        };
        let bps = clamp_bandwidth(bps);
        self.inner.bandwidth.store(bps, Ordering::Relaxed);
        let layout = self.inner.layout();
        let root = self.inner.download_root();
        save_settings(
            &self.inner.cfg.data_dir,
            &layout,
            bps,
            &root.display().to_string(),
        )
        .map_err(|e| format!("could not persist bandwidth limit: {e}"))?;
        {
            let mut st = self.inner.state.lock().unwrap();
            st.snap.bandwidth_limit_bps = bps;
        }
        let detail = if bps == 0 {
            "Bandwidth limit cleared (unlimited).".to_string()
        } else {
            format!("Bandwidth capped at {bps} bytes per second.")
        };
        self.inner.activity_push("session", &detail);
        Ok(())
    }

    /// Disconnect & revoke all: cancel the active session, revoke offers and
    /// tickets, disarm trusted receive, and clear session keys (doc 03 §4.11).
    fn cmd_disconnect_all(&self) -> Result<(), String> {
        let had_session = self.inner.state.lock().unwrap().session.is_some();
        let cmd_tx = self
            .inner
            .state
            .lock()
            .unwrap()
            .session
            .as_ref()
            .map(|s| s.cmd_tx.clone());
        if let Some(tx) = cmd_tx {
            let _ = tx.send(SessionCmd::Revoke);
        }
        self.revoke_offer();
        if self.inner.state.lock().unwrap().snap.trusted_receive.armed {
            self.inner.disarm_trusted_receive("disconnect all");
        }
        {
            let mut st = self.inner.state.lock().unwrap();
            st.snap.phase = "idle".into();
            st.snap.offer = None;
            st.snap.offer_locked = false;
            st.snap.local_role = String::new();
            st.snap.manifest = None;
            st.snap.progress = None;
            st.snap.result = None;
            st.snap.error = None;
            st.snap.peer_alias = None;
            st.snap.peer_fingerprint = None;
            st.snap.phrase = None;
            st.snap.mode = None;
            st.snap.session_id_short = None;
            st.snap.reconnecting = false;
            st.snap.reconnect_restored = false;
            st.snap.discoverable = false;
            st.pending_trust = None;
        }
        self.inner
            .activity_push("session", "All connections were disconnected.");
        self.inner.refresh_trust_snapshot();
        self.inner.sync_advert();
        if !had_session {
            // Still valid: nothing active, but offers/tickets are cleared.
        }
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// Offer listener (host side)
// ---------------------------------------------------------------------------

fn offer_listener_thread(
    inner: Arc<EngineInner>,
    slot: Arc<Mutex<OfferSlot>>,
    stop: Arc<AtomicBool>,
    listener: TcpListener,
    server_cfg: Arc<rustls::ServerConfig>,
    cert_hash: [u8; 32],
) {
    let _ = listener.set_nonblocking(true);
    while !stop.load(Ordering::SeqCst) {
        {
            let slot = slot.lock().unwrap();
            if slot.offer.is_none() {
                break;
            }
        }
        match listener.accept() {
            Ok((stream, _)) => {
                let inner2 = inner.clone();
                let slot2 = slot.clone();
                let cfg = server_cfg.clone();
                let _ = std::thread::Builder::new()
                    .name("liora-offer-hs".into())
                    .spawn(move || {
                        let _ = stream.set_nodelay(true);
                        // The listener is non-blocking; make sure the accepted
                        // socket uses blocking I/O with explicit timeouts.
                        let _ = stream.set_nonblocking(false);
                        let _ = stream.set_read_timeout(Some(Duration::from_secs(8)));
                        let _ = stream.set_write_timeout(Some(Duration::from_secs(8)));
                        let Ok(conn) = tls::server_connection(cfg) else {
                            return;
                        };
                        let mut tls_conn = TlsConn::server(conn, stream);
                        if tls_conn
                            .finish_handshake(Duration::from_millis(5000))
                            .is_err()
                        {
                            return;
                        }
                        if tls_conn.alpn() != Some(liora_crypto::ALPN_CTRL) {
                            return;
                        }
                        let ident = inner2.identity.lock().unwrap().clone();
                        match host_handshake(tls_conn, &ident, cert_hash, &slot2) {
                            Ok(info) => {
                                let _ = start_session_thread(&inner2, info);
                            }
                            Err(e) => {
                                if std::env::var("LIORA_DEBUG").is_ok() {
                                    eprintln!("[liora] host_handshake failed: {e}");
                                }
                                let consumed = {
                                    let s = slot2.lock().unwrap();
                                    s.offer.is_none() && !s.locked
                                };
                                if consumed {
                                    reset_after_failed_claim(&inner2);
                                }
                            }
                        }
                    });
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(10));
            }
            Err(_) => std::thread::sleep(Duration::from_millis(10)),
        }
    }
}

fn reset_after_failed_claim(inner: &EngineInner) {
    let mut st = inner.state.lock().unwrap();
    if st.session.is_none() && st.snap.phase == "offer" {
        st.snap.phase = "idle".into();
        st.snap.offer = None;
        st.snap.local_role = String::new();
        st.snap.discoverable = false;
    }
    drop(st);
    inner.sync_advert();
}

// ---------------------------------------------------------------------------
// Trusted-receive listener (host side, doc 06 §6.4)
// ---------------------------------------------------------------------------

fn trusted_receive_listener_thread(
    inner: Arc<EngineInner>,
    stop: Arc<AtomicBool>,
    listener: TcpListener,
    server_cfg: Arc<rustls::ServerConfig>,
    cert_hash: [u8; 32],
) {
    let _ = listener.set_nonblocking(true);
    while !stop.load(Ordering::SeqCst) {
        // Auto-disarm once the armed session has been claimed or the window
        // elapsed (the engine tick also clears this, but stop it here too).
        {
            let st = inner.state.lock().unwrap();
            if !st.snap.trusted_receive.armed {
                break;
            }
        }
        match listener.accept() {
            Ok((stream, _)) => {
                let inner2 = inner.clone();
                let stop2 = stop.clone();
                let cfg = server_cfg.clone();
                let _ = std::thread::Builder::new()
                    .name("liora-trusted-hs".into())
                    .spawn(move || {
                        let _ = stream.set_nodelay(true);
                        let _ = stream.set_nonblocking(false);
                        let _ = stream.set_read_timeout(Some(Duration::from_secs(8)));
                        let _ = stream.set_write_timeout(Some(Duration::from_secs(8)));
                        let Ok(conn) = tls::server_connection(cfg) else {
                            return;
                        };
                        let mut tls_conn = TlsConn::server(conn, stream);
                        if tls_conn
                            .finish_handshake(Duration::from_millis(5000))
                            .is_err()
                        {
                            return;
                        }
                        if tls_conn.alpn() != Some(liora_crypto::ALPN_CTRL) {
                            return;
                        }
                        // Snapshot the trust store for the lookup.
                        let lookup = {
                            let trust = inner2.trust.lock().unwrap();
                            crate::trust::TrustLookup::from_store(&trust)
                        };
                        let ident = inner2.identity.lock().unwrap().clone();
                        match host_trusted_handshake(tls_conn, &ident, cert_hash, &lookup) {
                            Ok(info) => {
                                // Atomic disarm: a successful TRUSTED auth ends
                                // the armed window before the session starts.
                                let mut st = inner2.state.lock().unwrap();
                                if let Some(t) = st.trusted_receive.take() {
                                    t.stop.store(true, Ordering::SeqCst);
                                }
                                st.snap.trusted_receive = TrustedReceiveView::default();
                                drop(st);
                                inner2.activity_push("session", "A trusted device connected.");
                                let _ = start_session_thread(&inner2, info);
                                stop2.store(true, Ordering::SeqCst);
                            }
                            Err(e) => {
                                if std::env::var("LIORA_DEBUG").is_ok() {
                                    eprintln!("[liora] trusted handshake failed: {e}");
                                }
                                inner2.activity_push(
                                    "pairing",
                                    "A trusted connection attempt was rejected.",
                                );
                            }
                        }
                    });
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(10));
            }
            Err(_) => std::thread::sleep(Duration::from_millis(10)),
        }
    }
}

// ---------------------------------------------------------------------------
// Session installation
// ---------------------------------------------------------------------------

fn start_session_thread(inner: &Arc<EngineInner>, info: SessionInfo) -> Result<(), String> {
    let (token, outgoing, session_id, is_sender, session_was_trusted) = {
        let mut st = inner.state.lock().unwrap();
        if st.session.is_some() {
            return Err("a session is already active".into());
        }
        if let Some(o) = st.offer.take() {
            o.stop.store(true, Ordering::SeqCst);
        }
        let token = st.next_token;
        st.next_token += 1;
        let outgoing = st.outgoing.clone();
        let session_id = info.session_id;
        let is_sender = info.is_sender;
        let phrase = info.phrase.clone();
        let mode = mode_str(info.mode).to_string();
        let short = session_short(&session_id);
        // A QR/CODE session leaves the peer available for an explicit
        // "Trust this device" opt-in; a TRUSTED session is already trusted.
        if info.mode == MODE_QR || info.mode == MODE_CODE {
            st.pending_trust = Some(PendingTrust {
                peer_identity: info.peer_identity.clone(),
                alias: info
                    .peer_alias
                    .clone()
                    .unwrap_or_else(|| "Trusted device".into()),
                phrase: phrase.clone(),
                mode: info.mode,
            });
        } else {
            st.pending_trust = None;
            // Trusted session: refresh last-seen on the matching entry.
            let mut trust = inner.trust.lock().unwrap();
            if let Some(entry) = trust.find_identity(&info.peer_identity) {
                let id = entry.id.clone();
                trust.touch_seen(&id);
                let _ = trust.save(&inner.cfg.data_dir);
            }
        }
        st.snap.phase = "connecting".into();
        st.snap.local_role = if is_sender { "sender" } else { "receiver" }.into();
        st.snap.peer_alias = info.peer_alias.clone();
        st.snap.peer_fingerprint = Some(identity_fingerprint(&info.peer_identity));
        st.snap.phrase = Some(phrase);
        st.snap.mode = Some(mode);
        st.snap.session_id_short = Some(short);
        st.snap.error = None;
        st.snap.result = None;
        st.snap.manifest = None;
        st.snap.offer = None;
        st.snap.offer_locked = false;
        st.snap.progress = Some(ProgressView::default());
        st.snap.reconnecting = false;
        st.snap.reconnect_restored = false;
        st.reconnect_deadline = None;
        let was_trusted = info.mode == MODE_TRUSTED;
        #[cfg(debug_assertions)]
        inner.drop_control.store(false, Ordering::SeqCst);
        (token, outgoing, session_id, is_sender, was_trusted)
    };
    // Activity logging must happen OUTSIDE the state lock (activity_push takes
    // the same mutex; std Mutex is not reentrant).
    inner.activity_push(
        "pairing",
        if session_was_trusted {
            "A trusted device paired."
        } else {
            "A device paired."
        },
    );
    let (cmd_tx, cmd_rx) = mpsc::channel();
    let inner2 = inner.clone();
    let thread = std::thread::Builder::new()
        .name("liora-session".into())
        .spawn(move || run_session(inner2, token, info, cmd_rx, outgoing))
        .map_err(|e| e.to_string())?;
    let mut st = inner.state.lock().unwrap();
    st.session = Some(SessionRuntime {
        token,
        cmd_tx,
        session_id,
        is_sender,
        thread: Some(thread),
    });
    drop(st);
    inner.refresh_trust_snapshot();
    inner.sync_advert();
    Ok(())
}

// ---------------------------------------------------------------------------
// Session runner
// ---------------------------------------------------------------------------

fn run_session(
    inner: Arc<EngineInner>,
    token: u64,
    info: SessionInfo,
    cmd_rx: Receiver<SessionCmd>,
    outgoing: Option<SourceManifest>,
) {
    let is_sender = info.is_sender;
    let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if is_sender {
            sender_session(&inner, token, info, cmd_rx, outgoing)
        } else {
            receiver_session(&inner, token, info, cmd_rx)
        }
    }));
    if outcome.is_err() {
        edbg!("session panicked (is_sender={is_sender}); finalizing failed");
        finalize(
            &inner,
            token,
            "failed",
            ResultView {
                kind: "failed".into(),
                title: "Transfer failed".into(),
                message: "An internal error ended the session.".into(),
                reason: Some(2014),
                files: Vec::new(),
                files_delivered: 0,
                bytes_delivered: 0,
            },
        );
    }
}

fn finalize(inner: &EngineInner, token: u64, phase: &str, result: ResultView) {
    let mut st = inner.state.lock().unwrap();
    if st.session.as_ref().map(|s| s.token) != Some(token) {
        return;
    }
    st.snap.phase = phase.to_string();
    st.snap.result = Some(result);
    st.session = None;
    drop(st);
    inner.sync_advert();
}

fn set_phase(inner: &EngineInner, token: u64, phase: &str) {
    let mut st = inner.state.lock().unwrap();
    if st.session.as_ref().map(|s| s.token) != Some(token) {
        return;
    }
    st.snap.phase = phase.to_string();
}

fn set_progress(inner: &EngineInner, token: u64, progress: ProgressView) {
    let mut st = inner.state.lock().unwrap();
    if st.session.as_ref().map(|s| s.token) != Some(token) {
        return;
    }
    st.snap.progress = Some(progress);
}

fn current_phase(inner: &EngineInner, token: u64) -> String {
    let st = inner.state.lock().unwrap();
    if st.session.as_ref().map(|s| s.token) == Some(token) {
        st.snap.phase.clone()
    } else {
        String::new()
    }
}

// ---------------------------------------------------------------------------
// Sender session
// ---------------------------------------------------------------------------

#[derive(Clone)]
struct TicketBatchInfo {
    tickets: Vec<(Vec<u8>, Vec<u8>)>,
    addresses: Vec<Ipv4Addr>,
    port: u16,
    pin: [u8; 32],
}

fn validate_ticket_batch(
    batch: &msg::DataTicketBatch,
    allow_loopback: bool,
    expected_epoch: u32,
) -> Result<TicketBatchInfo, Fail> {
    if batch.epoch != expected_epoch {
        return Err((2009, reason_message(2009).into()));
    }
    if batch.tickets.is_empty() || batch.tickets.len() > DATA_TICKETS {
        return Err((2004, reason_message(2004).into()));
    }
    let mut tickets = Vec::new();
    for t in &batch.tickets {
        if t.ticket_id.len() != 16 || t.secret.len() != 32 {
            return Err((2004, reason_message(2004).into()));
        }
        tickets.push((t.ticket_id.clone(), t.secret.clone()));
    }
    if batch.data_cert_spki_sha256.len() != 32 || batch.data_port == 0 {
        return Err((2004, reason_message(2004).into()));
    }
    let mut pin = [0u8; 32];
    pin.copy_from_slice(&batch.data_cert_spki_sha256);
    let mut addresses = Vec::new();
    for a in &batch.data_addresses {
        if a.len() == 4 {
            let mut oct = [0u8; 4];
            oct.copy_from_slice(a);
            let ip = Ipv4Addr::from(oct);
            if (allow_loopback && ip.is_loopback()) || liora_discovery::is_local_lan_target(ip) {
                if !addresses.contains(&ip) {
                    addresses.push(ip);
                }
            }
        }
    }
    if addresses.is_empty() {
        return Err((2004, reason_message(2004).into()));
    }
    Ok(TicketBatchInfo {
        tickets,
        addresses,
        port: batch.data_port as u16,
        pin,
    })
}

fn sender_session(
    inner: &EngineInner,
    token: u64,
    info: SessionInfo,
    cmd_rx: Receiver<SessionCmd>,
    outgoing: Option<SourceManifest>,
) {
    let manifest = match outgoing {
        Some(m) => m,
        None => {
            finalize(
                inner,
                token,
                "failed",
                ResultView {
                    kind: "failed".into(),
                    title: "Transfer failed".into(),
                    message: "No files were selected.".into(),
                    reason: Some(2014),
                    files: Vec::new(),
                    files_delivered: 0,
                    bytes_delivered: 0,
                },
            );
            return;
        }
    };
    let ctx = SenderCtx::new(manifest.clone(), inner.bandwidth.clone());
    sender_run(inner, token, info, cmd_rx, manifest, ctx.clone());
    ctx.cancel();
}

fn sender_run(
    inner: &EngineInner,
    token: u64,
    info: SessionInfo,
    cmd_rx: Receiver<SessionCmd>,
    manifest: SourceManifest,
    ctx: Arc<SenderCtx>,
) {
    let peer_caps = info.peer_caps;
    let SessionInfo {
        tls,
        seq_tx,
        seq_rx,
        session_id,
        ..
    } = info;
    // The sender pushes control messages via `send_now`; the queue receiver is
    // still required by `CtrlConn` (kept open so the pump never sees a closed
    // channel).
    let (_out_tx, out_rx) = mpsc::channel::<msg::envelope::Body>();
    let mut ctrl = CtrlConn::new(tls, out_rx, seq_tx, seq_rx);
    ctrl.tag = "sender";
    // Poll I/O: the read timeout MUST be shorter than the 2 s heartbeat so
    // `pump_read` returns between heartbeats and `tick` can deliver inbox
    // messages (otherwise a continuous heartbeat stream starves the loop).
    ctrl.set_read_timeout(Duration::from_millis(50));
    let exporter_d = match ctrl.export(EXPORTER_LABEL_DATA, &session_id) {
        Ok(e) => e,
        Err(e) => {
            finalize(
                inner,
                token,
                "failed",
                failed_result(2014, &e.to_string(), &manifest),
            );
            return;
        }
    };

    let total_files = manifest.begin.total_files;
    let total_bytes = manifest.begin.total_bytes;

    // Send the manifest.
    let mut begin = manifest.begin;
    begin.capabilities = LOCAL_CAPS;
    edbg!(
        "sender: sending ManifestBegin entries={} bytes={}",
        manifest.entries.len(),
        total_bytes
    );
    if ctrl
        .send_now(msg::envelope::Body::ManifestBegin(begin))
        .is_err()
    {
        edbg!("sender: ManifestBegin send failed");
        finalize(
            inner,
            token,
            "failed",
            failed_result(2014, "The connection was lost.", &manifest),
        );
        return;
    }
    for entries in chunk_manifest(&manifest.entries) {
        if ctrl
            .send_now(msg::envelope::Body::ManifestChunk(msg::ManifestChunk {
                entries,
            }))
            .is_err()
        {
            edbg!("sender: ManifestChunk send failed");
            finalize(
                inner,
                token,
                "failed",
                failed_result(2014, "The connection was lost.", &manifest),
            );
            return;
        }
    }
    edbg!("sender: manifest sent, waiting for decision");
    set_phase(inner, token, "waiting_accept");
    set_progress(
        inner,
        token,
        ProgressView {
            total_bytes,
            files_total: total_files,
            ..Default::default()
        },
    );

    let mut tickets: Option<TicketBatchInfo> = None;
    // Latest DataTicketBatch seen (kept for resume reconnects).
    let mut latest_batch: Option<TicketBatchInfo> = None;
    // Epoch we have already spawned data workers for.
    let mut spawned_epoch: Option<u32> = None;
    // Latest unused ResumeGrant from the receiver.
    let mut grant: Option<ResumeGrantInfo> = None;
    // Set after a successful ResumeAck; we then wait for the fresh
    // DataTicketBatch + TransferState before re-spawning workers.
    let mut awaiting_resume_state = false;
    let mut current_epoch = 0u32;
    let mut accepted = false;
    let mut session_ok_sent = false;
    let mut verified_count = 0u32;
    let mut paused = false;
    let session_start = Instant::now();
    let mut last_progress = Instant::now();
    let mut last_done = 0u64;
    let mut last_speed_t = Instant::now();
    let mut bps = 0u64;
    // Smoothed speed (EMA over ~0.8s) so the meter does not oscillate between
    // 0 and a spike as 4 MiB parts are acknowledged.
    let mut bps_f = 0f64;

    loop {
        // Debug test hook: drop only once a resume grant has been stored, so
        // the resume path is exercised instead of a plain connection loss.
        #[cfg(debug_assertions)]
        if grant.is_some() && inner.take_drop_control() {
            ctrl.drop_socket();
        }
        // Commands.
        loop {
            match cmd_rx.try_recv() {
                Ok(SessionCmd::Pause) if !paused => {
                    ctx.request_pause();
                }
                Ok(SessionCmd::Resume) if paused => {
                    ctx.resume();
                    let _ = ctrl.send_now(msg::envelope::Body::ControlCommand(control_command(
                        CMD_RESUME,
                    )));
                    paused = false;
                    set_phase(inner, token, "transferring");
                }
                Ok(SessionCmd::Cancel) => {
                    ctx.cancel();
                    let _ = ctrl.send_now(msg::envelope::Body::ControlCommand(control_command(
                        CMD_CANCEL,
                    )));
                    let _ = ctrl.send_now(msg::envelope::Body::SessionComplete(session_complete(
                        RES_CANCELLED,
                        2011,
                        0,
                        0,
                    )));
                    finalize(inner, token, "cancelled", cancelled_result(&manifest));
                    return;
                }
                Ok(SessionCmd::Revoke) => {
                    ctx.cancel();
                    let _ = ctrl.send_now(msg::envelope::Body::GoAway(msg::GoAway {
                        code: GOAWAY_SESSION_ENDED,
                    }));
                    finalize(
                        inner,
                        token,
                        "failed",
                        ResultView {
                            kind: "failed".into(),
                            title: "Session ended".into(),
                            message: "This trusted device was removed.".into(),
                            reason: None,
                            files: sender_result_files(&manifest),
                            files_delivered: 0,
                            bytes_delivered: 0,
                        },
                    );
                    return;
                }
                Ok(_) => {}
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    edbg!("sender: command channel disconnected, exiting");
                    return;
                }
            }
        }

        // Worker failure?
        let fail = ctx.shared.lock().unwrap().fail_reason;
        if let Some(code) = fail {
            edbg!("sender: worker reported failure code={code}");
            finalize(
                inner,
                token,
                "failed",
                failed_result(code, reason_message(code), &manifest),
            );
            return;
        }

        // Pause drain: once every in-flight part is acked, confirm PAUSED.
        {
            let st = ctx.shared.lock().unwrap();
            if st.pause_requested && !st.paused && st.unacked == 0 && !st.cancelled {
                drop(st);
                ctx.mark_paused();
                let _ = ctrl.send_now(msg::envelope::Body::ControlCommand(control_command(
                    CMD_PAUSED,
                )));
                paused = true;
                set_phase(inner, token, "paused");
            }
        }

        // FileComplete for files whose parts are all acked (in order).
        for fc in drain_file_completes(&ctx) {
            if ctrl
                .send_now(msg::envelope::Body::FileComplete(fc))
                .is_err()
            {
                finalize(
                    inner,
                    token,
                    "failed",
                    failed_result(2014, "The connection was lost.", &manifest),
                );
                return;
            }
        }

        // All files verified -> tell the receiver we are done (once).
        if !session_ok_sent && accepted && (total_files == 0 || verified_count >= total_files) {
            edbg!(
                "sender: all {} files verified -> SessionComplete OK",
                total_files
            );
            let _ = ctrl.send_now(msg::envelope::Body::SessionComplete(session_complete(
                RES_OK,
                0,
                u64::from(total_files),
                total_bytes,
            )));
            session_ok_sent = true;
        }

        // Progress.
        if last_progress.elapsed() >= Duration::from_millis(200) {
            last_progress = Instant::now();
            let done = ctx.shared.lock().unwrap().done_bytes;
            let now = Instant::now();
            let dt = now.duration_since(last_speed_t).as_secs_f64();
            if dt > 0.0 {
                // Exponential moving average (~0.8s time constant) instead of a
                // raw per-window delta: `done_bytes` advances in acknowledged
                // part jumps, so a raw delta oscillates between 0 and a spike.
                let instant = (done.saturating_sub(last_done)) as f64 / dt;
                bps_f = bps_f * 0.75 + instant * 0.25;
                bps = bps_f as u64;
                last_done = done;
                last_speed_t = now;
            }
            let percent = if total_bytes > 0 {
                (done as f64 / total_bytes as f64 * 100.0).min(100.0)
            } else {
                0.0
            };
            let remaining = total_bytes.saturating_sub(done);
            let eta_ms = if bps > 0 && remaining > 0 {
                (remaining as f64 / bps as f64 * 1000.0).min(u64::MAX as f64) as u64
            } else {
                0
            };
            set_progress(
                inner,
                token,
                ProgressView {
                    total_bytes,
                    done_bytes: done,
                    files_total: total_files,
                    files_done: verified_count,
                    bytes_per_sec: bps,
                    current_file: String::new(),
                    percent,
                    elapsed_ms: session_start.elapsed().as_millis() as u64,
                    eta_ms,
                },
            );
        }

        // Control tick.
        match ctrl.tick(true) {
            Ok(Some(inc)) => {
                let mut spawn_workers = false;
                match inc.body {
                    msg::envelope::Body::ManifestDecision(d) => {
                        edbg!("sender: ManifestDecision accept={}", d.accept);
                        if !d.accept {
                            finalize(inner, token, "declined", declined_result(&manifest));
                            return;
                        }
                        accepted = true;
                        set_phase(inner, token, "preparing");
                    }
                    msg::envelope::Body::DataTickets(b) => {
                        edbg!(
                            "sender: DataTicketBatch epoch={} tickets={}",
                            b.epoch,
                            b.tickets.len()
                        );
                        match validate_ticket_batch(
                            &b,
                            inner.cfg.allow_loopback_join,
                            current_epoch,
                        ) {
                            Ok(info) => {
                                latest_batch = Some(info.clone());
                                if awaiting_resume_state {
                                    // Post-resume: wait for TransferState before
                                    // re-spawning workers so missing parts are known.
                                    tickets = Some(info);
                                } else {
                                    tickets = Some(info);
                                    spawn_workers = spawned_epoch != Some(current_epoch);
                                }
                            }
                            Err((code, msg)) => {
                                edbg!("sender: ticket batch invalid: {msg}");
                                finalize(
                                    inner,
                                    token,
                                    "failed",
                                    failed_result(code, &msg, &manifest),
                                );
                                return;
                            }
                        }
                    }
                    msg::envelope::Body::ResumeGrant(rg) => {
                        // Store the latest unused grant for resume (doc 06 §10.2).
                        if rg.token_id.len() == 16 && rg.secret.len() == 32 {
                            let mut token_id = [0u8; 16];
                            token_id.copy_from_slice(&rg.token_id);
                            let mut secret = [0u8; 32];
                            secret.copy_from_slice(&rg.secret);
                            grant = Some(ResumeGrantInfo {
                                token_id,
                                secret,
                                next_epoch: rg.next_epoch,
                            });
                            edbg!("sender: stored ResumeGrant next_epoch={}", rg.next_epoch);
                        }
                    }
                    msg::envelope::Body::TransferState(ts) => {
                        // Post-resume authoritative state: rebuild sender job
                        // tables, then spawn workers for the missing parts.
                        edbg!(
                            "sender: TransferState first_incomplete_file={}",
                            ts.first_incomplete_file
                        );
                        let published = ctx.apply_transfer_state(&ts);
                        verified_count = published;
                        session_ok_sent = false;
                        if let Some(t) = tickets.take() {
                            spawned_epoch = Some(current_epoch);
                            spawn_sender_workers(
                                inner,
                                &ctx,
                                session_id,
                                exporter_d,
                                &t,
                                ctx.current_generation(),
                            );
                            awaiting_resume_state = false;
                        }
                        set_phase(inner, token, if paused { "paused" } else { "transferring" });
                    }
                    msg::envelope::Body::PartAck(pa) => {
                        edbg!(
                            "sender: PartAck file={} part={} status={}",
                            pa.file_index,
                            pa.part_index,
                            pa.status
                        );
                        ctx.on_part_ack(pa.file_index, pa.part_index, pa.status as u8);
                    }
                    msg::envelope::Body::FileVerified(fv) => match fv.status {
                        1 => {
                            verified_count = verified_count.saturating_add(1);
                            edbg!(
                                "sender: FileVerified ok file={} count={}/{}",
                                fv.file_index,
                                verified_count,
                                total_files
                            );
                        }
                        2 => {
                            finalize(
                                inner,
                                token,
                                "failed",
                                failed_result(2005, reason_message(2005), &manifest),
                            );
                            return;
                        }
                        3 => {
                            finalize(
                                inner,
                                token,
                                "failed",
                                failed_result(2006, reason_message(2006), &manifest),
                            );
                            return;
                        }
                        4 => {
                            finalize(
                                inner,
                                token,
                                "failed",
                                failed_result(2015, reason_message(2015), &manifest),
                            );
                            return;
                        }
                        _ => {}
                    },
                    msg::envelope::Body::ControlCommand(cc) => match cc.command {
                        CMD_PAUSE => ctx.request_pause(),
                        CMD_RESUME => {
                            ctx.resume();
                            paused = false;
                            set_phase(inner, token, "transferring");
                        }
                        CMD_CANCEL => {
                            ctx.cancel();
                            finalize(inner, token, "cancelled", cancelled_result(&manifest));
                            return;
                        }
                        CMD_PAUSED => {
                            paused = true;
                            set_phase(inner, token, "paused");
                        }
                        _ => {}
                    },
                    msg::envelope::Body::Error(e) => {
                        finalize(
                            inner,
                            token,
                            "failed",
                            failed_result(e.code, reason_message(e.code), &manifest),
                        );
                        return;
                    }
                    msg::envelope::Body::GoAway(g) => {
                        if g.code == 1001 {
                            finalize(inner, token, "cancelled", cancelled_result(&manifest));
                        } else {
                            finalize(
                                inner,
                                token,
                                "failed",
                                failed_result(2014, "The connection was closed.", &manifest),
                            );
                        }
                        return;
                    }
                    msg::envelope::Body::SessionComplete(sc) => match sc.result {
                        RES_OK => {
                            finalize(
                                inner,
                                token,
                                "completed",
                                completed_result(&manifest, sc.bytes_delivered.max(total_bytes)),
                            );
                            return;
                        }
                        RES_DECLINED => {
                            finalize(inner, token, "declined", declined_result(&manifest));
                            return;
                        }
                        RES_CANCELLED => {
                            finalize(inner, token, "cancelled", cancelled_result(&manifest));
                            return;
                        }
                        _ => {
                            let reason = if sc.reason != 0 { sc.reason } else { 2014 };
                            finalize(
                                inner,
                                token,
                                "failed",
                                failed_result(reason, reason_message(reason), &manifest),
                            );
                            return;
                        }
                    },
                    msg::envelope::Body::Ping(p) => {
                        let _ =
                            ctrl.send_now(msg::envelope::Body::Pong(msg::Pong { nonce: p.nonce }));
                    }
                    msg::envelope::Body::Pong(_) => {}
                    other => {
                        let _ =
                            ctrl.send_now(msg::envelope::Body::GoAway(msg::GoAway { code: 1002 }));
                        finalize(
                            inner,
                            token,
                            "failed",
                            failed_result(
                                2009,
                                &format!("unexpected message: {other:?}"),
                                &manifest,
                            ),
                        );
                        return;
                    }
                }
                if spawn_workers {
                    if let Some(t) = tickets.take() {
                        spawned_epoch = Some(current_epoch);
                        spawn_sender_workers(
                            inner,
                            &ctx,
                            session_id,
                            exporter_d,
                            &t,
                            ctx.current_generation(),
                        );
                        set_phase(inner, token, "transferring");
                    }
                }
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(5)),
            Err(e) => {
                edbg!("sender: control tick error: {e}");
                // Control lost. If every file was verified, treat as success.
                if total_files == 0 || verified_count >= total_files {
                    finalize(
                        inner,
                        token,
                        "completed",
                        completed_result(&manifest, total_bytes),
                    );
                    return;
                }
                // Resume is possible only after Accept, with a stored grant,
                // a known data endpoint, and a peer that advertises CAP_RESUME
                // (doc 06 §10.4).
                let can_resume = accepted
                    && grant.is_some()
                    && latest_batch.is_some()
                    && peer_caps & CAP_RESUME != 0
                    && !awaiting_resume_state;
                if !can_resume {
                    finalize(
                        inner,
                        token,
                        "failed",
                        failed_result(2014, "The connection was lost.", &manifest),
                    );
                    return;
                }
                match sender_try_resume(
                    inner,
                    token,
                    &mut ctrl,
                    &ctx,
                    session_id,
                    grant.as_ref().unwrap(),
                    latest_batch.as_ref().unwrap(),
                    &mut current_epoch,
                ) {
                    Ok(new_epoch) => {
                        edbg!("sender: resumed at epoch={new_epoch}");
                        current_epoch = new_epoch;
                        awaiting_resume_state = true;
                        spawned_epoch = None;
                        session_ok_sent = false;
                        let mut st = inner.state.lock().unwrap();
                        if st.session.as_ref().map(|s| s.token) == Some(token) {
                            st.snap.reconnecting = false;
                            st.snap.reconnect_restored = true;
                        }
                        drop(st);
                        inner.activity_push(
                            "session",
                            "A transfer resumed after a connection drop.",
                        );
                        inner.reconnect_deadline_clear();
                        set_phase(inner, token, if paused { "paused" } else { "preparing" });
                    }
                    Err((code, message)) => {
                        finalize(
                            inner,
                            token,
                            "failed",
                            failed_result(code, &message, &manifest),
                        );
                        return;
                    }
                }
            }
        }
    }
}

/// Attempt to resume the control connection after a drop (doc 06 §10.3).
/// Retries within `resume_window()`; returns the new epoch on success.
fn sender_try_resume(
    inner: &EngineInner,
    token: u64,
    ctrl: &mut CtrlConn,
    ctx: &Arc<SenderCtx>,
    session_id: [u8; 16],
    grant: &ResumeGrantInfo,
    batch: &TicketBatchInfo,
    current_epoch: &mut u32,
) -> Result<u32, Fail> {
    let allow_loopback = inner.cfg.allow_loopback_join;
    let target_epoch = grant.next_epoch;
    // Retire current data workers/sockets for this generation.
    ctx.begin_reconnect();
    {
        let mut st = inner.state.lock().unwrap();
        if st.session.as_ref().map(|s| s.token) == Some(token) {
            st.snap.phase = "reconnecting".into();
            st.snap.reconnecting = true;
            st.snap.reconnect_deadline_ms = resume_window().as_millis() as u64;
        }
    }
    inner.reconnect_deadline_set(resume_window());
    let deadline = Instant::now() + resume_window();
    let ctxv = resume_context(&session_id);
    while Instant::now() < deadline {
        // Connect to the receiver's data listener using the resume control ALPN.
        match workers::connect_control_resume(
            &batch.addresses,
            batch.port,
            &batch.pin,
            allow_loopback,
        ) {
            Ok(mut tls) => {
                let exporter_r = match tls.export(EXPORTER_LABEL_BIND, &ctxv) {
                    Ok(e) => e,
                    Err(_) => {
                        std::thread::sleep(Duration::from_millis(200));
                        continue;
                    }
                };
                let mac = resume_auth_mac(
                    &grant.secret,
                    &exporter_r,
                    &session_id,
                    &grant.token_id,
                    target_epoch,
                );
                let auth = msg::ResumeAuth {
                    session_id: session_id.to_vec(),
                    token_id: grant.token_id.to_vec(),
                    target_epoch,
                    mac: mac.to_vec(),
                };
                if write_raw_envelope(
                    &mut tls,
                    target_epoch,
                    0,
                    msg::envelope::Body::ResumeAuth(auth),
                )
                .is_err()
                {
                    std::thread::sleep(Duration::from_millis(200));
                    continue;
                }
                // Take over the control pump on the new connection. The
                // protocol restarts sender control sequence numbers at 0 on
                // the resumed connection (ResumeAuth itself is seq 0 on the
                // raw stream; see doc 06 §10.3 step 4).
                ctrl.replace_tls(tls, target_epoch, 0, 0);
                ctrl.set_read_timeout(Duration::from_millis(50));
                // Wait for the ResumeAck (first frame on the new epoch).
                let ack_deadline = Instant::now() + Duration::from_secs(5);
                loop {
                    if Instant::now() > ack_deadline {
                        break;
                    }
                    match ctrl.tick(false) {
                        Ok(Some(inc)) => match inc.body {
                            msg::envelope::Body::ResumeAck(ra) => {
                                if ra.session_id.as_slice() != session_id
                                    || ra.token_id.as_slice() != grant.token_id
                                    || ra.new_epoch != target_epoch
                                    || ra.mac.len() != 32
                                {
                                    return Err((2009, reason_message(2009).into()));
                                }
                                let expected = resume_ack_mac(
                                    &grant.secret,
                                    &exporter_r,
                                    &session_id,
                                    &grant.token_id,
                                    target_epoch,
                                );
                                let mut got = [0u8; 32];
                                got.copy_from_slice(&ra.mac);
                                use subtle::ConstantTimeEq;
                                if !bool::from(got.ct_eq(&expected)) {
                                    return Err((2004, reason_message(2004).into()));
                                }
                                return Ok(target_epoch);
                            }
                            msg::envelope::Body::GoAway(g) if g.code == GOAWAY_RESUME_FAILED => {
                                return Err((2008, reason_message(2008).into()));
                            }
                            msg::envelope::Body::Ping(p) => {
                                let _ = ctrl.send_now(msg::envelope::Body::Pong(msg::Pong {
                                    nonce: p.nonce,
                                }));
                            }
                            _ => {
                                // Unexpected pre-ack message; keep waiting briefly.
                            }
                        },
                        Ok(None) => std::thread::sleep(Duration::from_millis(20)),
                        Err(_) => break,
                    }
                }
                // No valid ack; retry the whole resume.
                std::thread::sleep(Duration::from_millis(200));
            }
            Err(_) => {
                std::thread::sleep(Duration::from_millis(250));
            }
        }
    }
    let _ = current_epoch;
    Err((
        2013,
        "Transfer stopped — partial files were removed.".into(),
    ))
}

fn spawn_sender_workers(
    inner: &EngineInner,
    ctx: &Arc<SenderCtx>,
    session_id: [u8; 16],
    exporter_d: [u8; 32],
    batch: &TicketBatchInfo,
    generation: u64,
) {
    let allow_loopback = inner.cfg.allow_loopback_join;
    for (idx, (tid, secret)) in batch.tickets.iter().enumerate() {
        let ctx = ctx.clone();
        let addresses = batch.addresses.clone();
        let tid = tid.clone();
        let secret = secret.clone();
        let stream_id = idx as u32;
        let port = batch.port;
        let pin = batch.pin;
        let _ = std::thread::Builder::new()
            .name("liora-sender-w".into())
            .spawn(move || {
                workers::sender_worker(
                    ctx,
                    session_id,
                    exporter_d,
                    addresses,
                    port,
                    pin,
                    tid,
                    secret,
                    stream_id,
                    allow_loopback,
                    generation,
                )
            });
    }
}

fn drain_file_completes(ctx: &SenderCtx) -> Vec<msg::FileComplete> {
    let file_entries: Vec<msg::ManifestEntry> = ctx
        .manifest
        .entries
        .iter()
        .filter(|e| e.kind == KIND_FILE)
        .cloned()
        .collect();
    let mut out = Vec::new();
    let mut st = ctx.shared.lock().unwrap();
    for (ord, fe) in file_entries.iter().enumerate() {
        if ord >= st.files.len() {
            break;
        }
        if st.files[ord].complete_sent {
            continue;
        }
        if st.files[ord].parts_acked < fe.part_count {
            break;
        }
        let mut hashes = Vec::with_capacity(fe.part_count as usize);
        let mut ok = true;
        for h in st.files[ord].part_hashes.iter() {
            match h {
                Some(x) => hashes.push(*x),
                None => {
                    ok = false;
                    break;
                }
            }
        }
        if !ok || hashes.len() != fe.part_count as usize {
            break;
        }
        let root = transfer::file_root(&hashes, fe.part_count, fe.size);
        st.files[ord].complete_sent = true;
        out.push(msg::FileComplete {
            file_index: fe.index,
            file_root: root.to_vec(),
            part_count: fe.part_count,
            size: fe.size,
        });
    }
    out
}

fn sender_result_files(manifest: &SourceManifest) -> Vec<SavedFileView> {
    manifest
        .files
        .iter()
        .map(|f| {
            let cat = storage::Category::from_u32(f.declared_category)
                .unwrap_or(storage::Category::Other);
            SavedFileView {
                name: workers::file_name(&f.relative_path).to_string(),
                relative_path: f.relative_path.clone(),
                category: cat.key().to_string(),
                category_dir: cat.dir_name().to_string(),
                size: f.size,
                final_path: String::new(),
                mime: f.declared_mime.clone(),
                blocked: false,
                // Sender-side display only; the receiver's import decides the
                // public layout from its own settings.
                as_shared: false,
            }
        })
        .collect()
}

fn completed_result(manifest: &SourceManifest, bytes: u64) -> ResultView {
    ResultView {
        kind: "completed".into(),
        title: "Delivered".into(),
        message: "Your files reached the receiver.".into(),
        reason: None,
        files: sender_result_files(manifest),
        files_delivered: manifest.begin.total_files as u64,
        bytes_delivered: bytes,
    }
}

fn declined_result(manifest: &SourceManifest) -> ResultView {
    ResultView {
        kind: "declined".into(),
        title: "Transfer declined".into(),
        message: "The receiver declined the transfer.".into(),
        reason: Some(2012),
        files: sender_result_files(manifest),
        files_delivered: 0,
        bytes_delivered: 0,
    }
}

fn cancelled_result(manifest: &SourceManifest) -> ResultView {
    ResultView {
        kind: "cancelled".into(),
        title: "Transfer cancelled".into(),
        message: "The transfer was cancelled.".into(),
        reason: Some(2011),
        files: sender_result_files(manifest),
        files_delivered: 0,
        bytes_delivered: 0,
    }
}

fn failed_result(code: u32, message: &str, manifest: &SourceManifest) -> ResultView {
    ResultView {
        kind: "failed".into(),
        title: "Transfer failed".into(),
        message: message.to_string(),
        reason: Some(code),
        files: sender_result_files(manifest),
        files_delivered: 0,
        bytes_delivered: 0,
    }
}

// ---------------------------------------------------------------------------
// Receiver session
// ---------------------------------------------------------------------------

enum FileOutcome {
    Published(SavedFileView),
    Pending,
    Integrity,
    Storage,
    Danger,
}

fn receiver_session(
    inner: &EngineInner,
    token: u64,
    info: SessionInfo,
    cmd_rx: Receiver<SessionCmd>,
) {
    let peer_caps = info.peer_caps;
    let peer_identity = info.peer_identity.clone();
    let SessionInfo {
        tls,
        seq_tx,
        seq_rx,
        session_id,
        ..
    } = info;
    // Per-device auto-accept: true only when this peer is a trusted device the
    // user explicitly opted in. Locks trust and auto_accept separately (never
    // held together) to keep lock ordering identical to the rest of the engine.
    let peer_auto_id = {
        let trust = inner.trust.lock().unwrap();
        trust.find_identity(&peer_identity).map(|e| e.id.clone())
    };
    let auto_accept_armed = match &peer_auto_id {
        Some(id) => inner.auto_accept.lock().unwrap().contains(id),
        None => false,
    };
    if auto_accept_armed {
        edbg!("receiver: peer auto-accept is ON for this trusted device");
    }
    edbg!("receiver: session start seq_tx={seq_tx} seq_rx={seq_rx} peer_caps={peer_caps:#x}");
    let (out_tx, out_rx) = mpsc::channel::<msg::envelope::Body>();
    let mut ctrl = CtrlConn::new(tls, out_rx, seq_tx, seq_rx);
    ctrl.tag = "receiver";
    // Poll I/O: the read timeout MUST be shorter than the 2 s heartbeat so
    // `pump_read` returns between heartbeats and `tick` can deliver inbox
    // messages (otherwise a continuous heartbeat stream starves the loop).
    ctrl.set_read_timeout(Duration::from_millis(50));
    let exporter_d = match ctrl.export(EXPORTER_LABEL_DATA, &session_id) {
        Ok(e) => e,
        Err(e) => {
            edbg!("receiver: exporter_d failed: {e}");
            finalize(
                inner,
                token,
                "failed",
                receiver_failed(2014, &e.to_string(), &[]),
            );
            return;
        }
    };
    edbg!("receiver: exporter_d ok, entering loop");

    let download_root = inner.download_root();
    let layout = inner.layout();
    // Staging root for pending parts. Created only at Accept (doc 08 §7.1:
    // nothing is written to disk before the receiver accepts).
    let pending_dir = download_root
        .join(".liora-pending")
        .join(hex_encode(&session_id));

    let mut saved: Vec<SavedFileView> = Vec::new();
    let mut recv_ctx: Option<Arc<ReceiverShared>> = None;
    let mut validated: Option<ValidatedManifest> = None;
    let mut assembler: Option<ManifestAssembler> = None;
    let mut review_ready = false;
    let mut accepted = false;
    let mut paused = false;
    let mut data_started = false;
    let session_start = Instant::now();
    let mut last_progress = Instant::now();
    let mut last_done = 0u64;
    let mut last_speed_t = Instant::now();
    let mut bps = 0u64;
    // Smoothed speed (EMA over ~0.8s) so the meter does not oscillate between
    // 0 and a spike as 4 MiB parts are acknowledged.
    let mut bps_f = 0f64;
    // Resume state (doc 06 §10).
    let mut resume_rx: Option<Receiver<ResumeCandidate>> = None;
    let mut grant: Option<ResumeGrantInfo> = None;
    let mut current_epoch = 0u32;
    let mut grace_deadline: Option<Instant> = None;
    let mut reconnecting = false;

    loop {
        #[cfg(debug_assertions)]
        if inner.take_drop_control() {
            ctrl.drop_socket();
        }
        // Commands.
        let mut want_cancel = false;
        loop {
            let mut received = cmd_rx.try_recv();
            // Per-device auto-accept: when no command arrived and this trusted
            // peer opted in, accept on the user's behalf by reusing the normal
            // Accept path below (manifest validation and the dangerous-content
            // gate still run; only the manual tap is skipped).
            if auto_accept_armed && received.is_err() && review_ready && !accepted {
                received = Ok(SessionCmd::Accept);
            }
            if let Ok(c) = &received {
                edbg!("receiver: cmd {c:?} (review_ready={review_ready} accepted={accepted})");
            }
            match received {
                Ok(SessionCmd::Accept) if review_ready && !accepted => {
                    edbg!("receiver: accept requested, building data context");
                    accepted = true;
                    review_ready = false;
                    let Some(v) = validated.as_ref() else {
                        continue;
                    };
                    // Now (and only now) is it safe to create staging dirs.
                    let _ = std::fs::create_dir_all(&pending_dir);
                    match build_receiver_context(
                        inner,
                        v,
                        session_id,
                        exporter_d,
                        out_tx.clone(),
                        &pending_dir,
                    ) {
                        Ok((ctx, rx)) => {
                            resume_rx = Some(rx);
                            // Protocol order (doc 06 §7.3 / §10.2):
                            // ManifestDecision → DataTicketBatch → ResumeGrant.
                            if let Err(e) = ctrl.send_now(msg::envelope::Body::ManifestDecision(
                                msg::ManifestDecision { accept: true },
                            )) {
                                edbg!("receiver: ManifestDecision send failed: {e}");
                                finalize(inner, token, "failed", receiver_failed(2014, &e, &saved));
                                cleanup_pending(&recv_ctx, &pending_dir);
                                return;
                            }
                            // Initial single-use grant for epoch 1 (doc 06 §10.2).
                            match new_resume_grant(1) {
                                Ok(g) => grant = Some(g),
                                Err(e) => {
                                    finalize(
                                        inner,
                                        token,
                                        "failed",
                                        receiver_failed(2014, &e, &saved),
                                    );
                                    cleanup_pending(&recv_ctx, &pending_dir);
                                    return;
                                }
                            }
                            if let Err(e) =
                                send_ticket_batch(&mut ctrl, &ctx, 0, grant.as_ref(), None)
                            {
                                edbg!("receiver: send_ticket_batch failed: {e}");
                                finalize(inner, token, "failed", receiver_failed(2014, &e, &saved));
                                cleanup_pending(&recv_ctx, &pending_dir);
                                return;
                            }
                            recv_ctx = Some(ctx);
                            set_phase(inner, token, "preparing");
                            edbg!("receiver: decision + tickets + grant sent, preparing");
                        }
                        Err(e) => {
                            edbg!("receiver: build_receiver_context failed: {e}");
                            finalize(inner, token, "failed", receiver_failed(2002, &e, &saved));
                            return;
                        }
                    }
                }
                Ok(SessionCmd::Decline) if review_ready => {
                    let _ = ctrl.send_now(msg::envelope::Body::ManifestDecision(
                        msg::ManifestDecision { accept: false },
                    ));
                    let _ = ctrl.send_now(msg::envelope::Body::SessionComplete(session_complete(
                        RES_DECLINED,
                        2012,
                        0,
                        0,
                    )));
                    finalize(inner, token, "declined", receiver_declined());
                    cleanup_pending(&recv_ctx, &pending_dir);
                    return;
                }
                Ok(SessionCmd::Pause)
                    if matches!(
                        current_phase(inner, token).as_str(),
                        "transferring" | "preparing"
                    ) =>
                {
                    let _ = ctrl.send_now(msg::envelope::Body::ControlCommand(control_command(
                        CMD_PAUSE,
                    )));
                }
                Ok(SessionCmd::Resume) if paused => {
                    if let Some(r) = &recv_ctx {
                        r.paused.store(false, Ordering::SeqCst);
                    }
                    let _ = ctrl.send_now(msg::envelope::Body::ControlCommand(control_command(
                        CMD_RESUME,
                    )));
                    paused = false;
                    set_phase(inner, token, "transferring");
                }
                Ok(SessionCmd::Cancel) => {
                    want_cancel = true;
                    break;
                }
                Ok(SessionCmd::Revoke) => {
                    let _ = ctrl.send_now(msg::envelope::Body::GoAway(msg::GoAway {
                        code: GOAWAY_SESSION_ENDED,
                    }));
                    cleanup_pending(&recv_ctx, &pending_dir);
                    finalize(
                        inner,
                        token,
                        "failed",
                        ResultView {
                            kind: "failed".into(),
                            title: "Session ended".into(),
                            message: "This trusted device was removed.".into(),
                            reason: None,
                            files: saved.clone(),
                            files_delivered: saved.len() as u64,
                            bytes_delivered: saved_bytes(&saved),
                        },
                    );
                    return;
                }
                Ok(_) => {}
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    cleanup_pending(&recv_ctx, &pending_dir);
                    return;
                }
            }
        }
        if want_cancel {
            cleanup_pending(&recv_ctx, &pending_dir);
            let _ = ctrl.send_now(msg::envelope::Body::ControlCommand(control_command(
                CMD_CANCEL,
            )));
            let _ = ctrl.send_now(msg::envelope::Body::SessionComplete(session_complete(
                RES_CANCELLED,
                2011,
                saved.len() as u64,
                saved_bytes(&saved),
            )));
            finalize(inner, token, "cancelled", receiver_cancelled(&saved));
            return;
        }

        // A resume candidate may arrive on the data listener even while the
        // control connection still looks alive (one-way failure, doc 06 §10.1).
        if accepted && recv_ctx.is_some() && peer_caps & CAP_RESUME != 0 {
            if let Some(rx) = resume_rx.as_mut() {
                if let Ok(cand) = rx.try_recv() {
                    let verdict = validate_resume_candidate(
                        &cand,
                        &session_id,
                        current_epoch,
                        grant.as_ref(),
                        &mut grace_deadline,
                    );
                    match verdict {
                        ResumeVerdict::Accepted => {
                            if let Err((code, message)) = apply_receiver_resume(
                                inner,
                                token,
                                &mut ctrl,
                                &mut recv_ctx,
                                &session_id,
                                cand,
                                &mut grant,
                                &mut current_epoch,
                                &mut paused,
                                &mut reconnecting,
                                grace_deadline,
                                &saved,
                                &validated,
                            ) {
                                cleanup_pending(&recv_ctx, &pending_dir);
                                finalize(
                                    inner,
                                    token,
                                    "failed",
                                    receiver_failed(code, &message, &saved),
                                );
                                return;
                            }
                            reconnecting = false;
                            inner.reconnect_deadline_clear();
                            let mut st = inner.state.lock().unwrap();
                            if st.session.as_ref().map(|s| s.token) == Some(token) {
                                st.snap.reconnecting = false;
                                st.snap.reconnect_restored = true;
                            }
                            drop(st);
                            set_phase(inner, token, if paused { "paused" } else { "transferring" });
                            continue;
                        }
                        ResumeVerdict::GraceExpired => {
                            cleanup_pending(&recv_ctx, &pending_dir);
                            finalize(
                                inner,
                                token,
                                "failed",
                                receiver_failed(
                                    2013,
                                    "Transfer stopped — partial files were removed.",
                                    &saved,
                                ),
                            );
                            return;
                        }
                        ResumeVerdict::Rejected => {
                            // Leave the live session untouched; tell the caller.
                            let mut tls = cand.tls;
                            let _ = write_raw_goaway(&mut tls, cand.epoch, GOAWAY_RESUME_FAILED);
                        }
                    }
                }
            }
        }

        // Danger / fatal from data workers.
        if let Some(r) = &recv_ctx {
            if let Some(file_index) = r.danger.lock().unwrap().take() {
                edbg!("receiver: danger gate triggered for file_index={file_index}");
                let _ = ctrl.send_now(msg::envelope::Body::FileVerified(msg::FileVerified {
                    file_index,
                    status: 4,
                }));
                let _ = ctrl.send_now(msg::envelope::Body::Error(msg::Error {
                    code: 2015,
                    detail: String::new(),
                }));
                let _ = ctrl.send_now(msg::envelope::Body::SessionComplete(session_complete(
                    RES_FAILED,
                    2015,
                    saved.len() as u64,
                    saved_bytes(&saved),
                )));
                cleanup_pending(&recv_ctx, &pending_dir);
                finalize(
                    inner,
                    token,
                    "failed",
                    receiver_failed(2015, reason_message(2015), &saved),
                );
                return;
            }
            if let Some(fatal) = r.fatal.lock().unwrap().take() {
                edbg!(
                    "receiver: data worker fatal code={} goaway={} file={:?} status={:?}",
                    fatal.code,
                    fatal.goaway,
                    fatal.file_index,
                    fatal.status
                );
                handle_receiver_fatal(&mut ctrl, &fatal);
                cleanup_pending(&recv_ctx, &pending_dir);
                finalize(
                    inner,
                    token,
                    "failed",
                    receiver_failed(fatal.code, reason_message(fatal.code), &saved),
                );
                return;
            }
        }

        // Progress / phase transition.
        if let Some(r) = &recv_ctx {
            let vb = r.verified_bytes.load(Ordering::SeqCst);
            if !data_started && vb > 0 {
                data_started = true;
                set_phase(inner, token, "transferring");
            }
            if last_progress.elapsed() >= Duration::from_millis(200) {
                last_progress = Instant::now();
                let total = validated.as_ref().map(|v| v.total_bytes()).unwrap_or(0);
                let files_total = validated
                    .as_ref()
                    .map(|v| v.files().count() as u32)
                    .unwrap_or(0);
                let now = Instant::now();
                let dt = now.duration_since(last_speed_t).as_secs_f64();
                if dt > 0.0 {
                    // Exponential moving average (~0.8s time constant) instead of
                    // a raw per-window delta, so the meter stays steady as parts
                    // are acknowledged in jumps.
                    let instant = (vb.saturating_sub(last_done)) as f64 / dt;
                    bps_f = bps_f * 0.75 + instant * 0.25;
                    bps = bps_f as u64;
                    last_done = vb;
                    last_speed_t = now;
                }
                let percent = if total > 0 {
                    (vb as f64 / total as f64 * 100.0).min(100.0)
                } else {
                    0.0
                };
                let remaining = total.saturating_sub(vb);
                let eta_ms = if bps > 0 && remaining > 0 {
                    (remaining as f64 / bps as f64 * 1000.0).min(u64::MAX as f64) as u64
                } else {
                    0
                };
                set_progress(
                    inner,
                    token,
                    ProgressView {
                        total_bytes: total,
                        done_bytes: vb,
                        files_total,
                        files_done: saved.len() as u32,
                        bytes_per_sec: bps,
                        current_file: String::new(),
                        percent,
                        elapsed_ms: session_start.elapsed().as_millis() as u64,
                        eta_ms,
                    },
                );
            }
        }

        // Control tick.
        match ctrl.tick(true) {
            Ok(Some(inc)) => {
                match inc.body {
                    msg::envelope::Body::ManifestBegin(b) => {
                        edbg!(
                            "receiver: ManifestBegin entries={} bytes={}",
                            b.total_entries,
                            b.total_bytes
                        );
                        if assembler.is_some() {
                            let (c, m) = (2009, reason_message(2009));
                            cleanup_pending(&recv_ctx, &pending_dir);
                            finalize(inner, token, "failed", receiver_failed(c, m, &saved));
                            return;
                        }
                        match ManifestAssembler::new(&b) {
                            Ok(a) => assembler = Some(a),
                            Err(e) => {
                                edbg!("receiver: ManifestBegin invalid: {e}");
                                cleanup_pending(&recv_ctx, &pending_dir);
                                finalize(
                                    inner,
                                    token,
                                    "failed",
                                    receiver_failed(2000, reason_message(2000), &saved),
                                );
                                return;
                            }
                        }
                    }
                    msg::envelope::Body::ManifestChunk(c) => {
                        let Some(a) = assembler.as_mut() else {
                            let (code, m) = (2009, reason_message(2009));
                            cleanup_pending(&recv_ctx, &pending_dir);
                            finalize(inner, token, "failed", receiver_failed(code, m, &saved));
                            return;
                        };
                        if let Err(e) = a.push_chunk(&c, inc.envelope_len as u32) {
                            let code = manifest_error_code(&e);
                            cleanup_pending(&recv_ctx, &pending_dir);
                            finalize(
                                inner,
                                token,
                                "failed",
                                receiver_failed(code, reason_message(code), &saved),
                            );
                            return;
                        }
                        if a.is_complete() {
                            let a = assembler.take().unwrap();
                            match a.finish() {
                                Ok(v) => {
                                    edbg!(
                                        "receiver: manifest complete, files={} dirs={}",
                                        v.files().count(),
                                        v.dirs().count()
                                    );
                                    let view =
                                        build_manifest_view(&v, &download_root, &inner.layout());
                                    validated = Some(v);
                                    {
                                        let mut st = inner.state.lock().unwrap();
                                        if st.session.as_ref().map(|s| s.token) == Some(token) {
                                            st.snap.manifest = Some(view);
                                            st.snap.phase = "manifest_review".into();
                                        }
                                    }
                                    review_ready = true;
                                }
                                Err(e) => {
                                    let code = manifest_error_code(&e);
                                    edbg!("receiver: manifest finish invalid: {e}");
                                    cleanup_pending(&recv_ctx, &pending_dir);
                                    finalize(
                                        inner,
                                        token,
                                        "failed",
                                        receiver_failed(code, reason_message(code), &saved),
                                    );
                                    return;
                                }
                            }
                        }
                    }
                    msg::envelope::Body::FileComplete(fc) => {
                        edbg!(
                            "receiver: FileComplete file={} parts={} size={}",
                            fc.file_index,
                            fc.part_count,
                            fc.size
                        );
                        let Some(r) = recv_ctx.clone() else {
                            cleanup_pending(&recv_ctx, &pending_dir);
                            finalize(
                                inner,
                                token,
                                "failed",
                                receiver_failed(2009, reason_message(2009), &saved),
                            );
                            return;
                        };
                        let mut outcome = handle_file_complete(&r, &fc, &download_root, &layout);
                        if matches!(outcome, FileOutcome::Pending) {
                            std::thread::sleep(Duration::from_millis(50));
                            outcome = handle_file_complete(&r, &fc, &download_root, &layout);
                        }
                        edbg!(
                            "receiver: FileComplete file={} outcome={:?}",
                            fc.file_index,
                            std::mem::discriminant(&outcome)
                        );
                        match outcome {
                            FileOutcome::Published(view) => {
                                saved.push(view);
                                let _ = ctrl.send_now(msg::envelope::Body::FileVerified(
                                    msg::FileVerified {
                                        file_index: fc.file_index,
                                        status: 1,
                                    },
                                ));
                            }
                            FileOutcome::Pending => {
                                cleanup_pending(&recv_ctx, &pending_dir);
                                finalize(
                                    inner,
                                    token,
                                    "failed",
                                    receiver_failed(2005, reason_message(2005), &saved),
                                );
                                return;
                            }
                            FileOutcome::Integrity => {
                                let _ = ctrl.send_now(msg::envelope::Body::FileVerified(
                                    msg::FileVerified {
                                        file_index: fc.file_index,
                                        status: 2,
                                    },
                                ));
                                cleanup_pending(&recv_ctx, &pending_dir);
                                finalize(
                                    inner,
                                    token,
                                    "failed",
                                    receiver_failed(2005, reason_message(2005), &saved),
                                );
                                return;
                            }
                            FileOutcome::Storage => {
                                let _ = ctrl.send_now(msg::envelope::Body::FileVerified(
                                    msg::FileVerified {
                                        file_index: fc.file_index,
                                        status: 3,
                                    },
                                ));
                                cleanup_pending(&recv_ctx, &pending_dir);
                                finalize(
                                    inner,
                                    token,
                                    "failed",
                                    receiver_failed(2006, reason_message(2006), &saved),
                                );
                                return;
                            }
                            FileOutcome::Danger => {
                                let _ = ctrl.send_now(msg::envelope::Body::FileVerified(
                                    msg::FileVerified {
                                        file_index: fc.file_index,
                                        status: 4,
                                    },
                                ));
                                cleanup_pending(&recv_ctx, &pending_dir);
                                finalize(
                                    inner,
                                    token,
                                    "failed",
                                    receiver_failed(2015, reason_message(2015), &saved),
                                );
                                return;
                            }
                        }
                    }
                    msg::envelope::Body::ControlCommand(cc) => match cc.command {
                        CMD_PAUSE => {}
                        CMD_RESUME => {
                            if let Some(r) = &recv_ctx {
                                r.paused.store(false, Ordering::SeqCst);
                            }
                            paused = false;
                            set_phase(inner, token, "transferring");
                        }
                        CMD_CANCEL => {
                            cleanup_pending(&recv_ctx, &pending_dir);
                            let _ = ctrl.send_now(msg::envelope::Body::SessionComplete(
                                session_complete(
                                    RES_CANCELLED,
                                    2011,
                                    saved.len() as u64,
                                    saved_bytes(&saved),
                                ),
                            ));
                            finalize(inner, token, "cancelled", receiver_cancelled(&saved));
                            return;
                        }
                        CMD_PAUSED => {
                            if let Some(r) = &recv_ctx {
                                r.paused.store(true, Ordering::SeqCst);
                            }
                            paused = true;
                            set_phase(inner, token, "paused");
                        }
                        _ => {}
                    },
                    msg::envelope::Body::Error(e) => {
                        cleanup_pending(&recv_ctx, &pending_dir);
                        finalize(
                            inner,
                            token,
                            "failed",
                            receiver_failed(e.code, reason_message(e.code), &saved),
                        );
                        return;
                    }
                    msg::envelope::Body::GoAway(g) => {
                        cleanup_pending(&recv_ctx, &pending_dir);
                        if g.code == 1001 {
                            finalize(inner, token, "cancelled", receiver_cancelled(&saved));
                        } else {
                            finalize(
                                inner,
                                token,
                                "failed",
                                receiver_failed(2014, "The connection was closed.", &saved),
                            );
                        }
                        return;
                    }
                    msg::envelope::Body::SessionComplete(sc) => {
                        edbg!(
                            "receiver: SessionComplete result={} reason={}",
                            sc.result,
                            sc.reason
                        );
                        match sc.result {
                            RES_OK => {
                                let files_total = saved.len() as u64;
                                let bytes = saved_bytes(&saved);
                                let _ = ctrl.send_now(msg::envelope::Body::SessionComplete(
                                    session_complete(RES_OK, 0, files_total, bytes),
                                ));
                                create_empty_dirs(validated.as_ref(), &download_root, &layout);
                                // Stop the data plane and remove the (now empty)
                                // staging dir; published files are untouched.
                                cleanup_pending(&recv_ctx, &pending_dir);
                                finalize(
                                    inner,
                                    token,
                                    "completed",
                                    receiver_completed(&saved, files_total, bytes),
                                );
                                return;
                            }
                            RES_DECLINED => {
                                finalize(inner, token, "declined", receiver_declined());
                                cleanup_pending(&recv_ctx, &pending_dir);
                                return;
                            }
                            RES_CANCELLED => {
                                cleanup_pending(&recv_ctx, &pending_dir);
                                finalize(inner, token, "cancelled", receiver_cancelled(&saved));
                                return;
                            }
                            _ => {
                                let reason = if sc.reason != 0 { sc.reason } else { 2014 };
                                cleanup_pending(&recv_ctx, &pending_dir);
                                finalize(
                                    inner,
                                    token,
                                    "failed",
                                    receiver_failed(reason, reason_message(reason), &saved),
                                );
                                return;
                            }
                        }
                    }
                    msg::envelope::Body::Ping(p) => {
                        let _ =
                            ctrl.send_now(msg::envelope::Body::Pong(msg::Pong { nonce: p.nonce }));
                    }
                    msg::envelope::Body::Pong(_) => {}
                    other => {
                        let _ =
                            ctrl.send_now(msg::envelope::Body::GoAway(msg::GoAway { code: 1002 }));
                        cleanup_pending(&recv_ctx, &pending_dir);
                        finalize(
                            inner,
                            token,
                            "failed",
                            receiver_failed(
                                2009,
                                &format!("unexpected message: {other:?}"),
                                &saved,
                            ),
                        );
                        return;
                    }
                }
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(5)),
            Err(e) => {
                edbg!("receiver: control tick error: {e}");
                // Resume is possible only after Accept with a stored grant and
                // a peer that advertises CAP_RESUME (doc 06 §10.4). Before
                // Accept there is nothing to resume.
                let can_resume = accepted
                    && recv_ctx.is_some()
                    && grant.is_some()
                    && peer_caps & CAP_RESUME != 0;
                if !can_resume {
                    cleanup_pending(&recv_ctx, &pending_dir);
                    finalize(
                        inner,
                        token,
                        "failed",
                        receiver_failed(2014, "The connection was lost.", &saved),
                    );
                    return;
                }
                // Enter the reconnect window and wait for a ResumeAuth on the
                // data listener (doc 06 §10.1/§10.3). The absolute grace
                // deadline starts at the first disconnect and is never extended.
                if grace_deadline.is_none() {
                    grace_deadline = Some(Instant::now() + resume_grace());
                }
                reconnecting = true;
                if let Some(r) = &recv_ctx {
                    r.reconnecting.store(true, Ordering::SeqCst);
                    r.tickets.lock().unwrap().clear();
                    r.shutdown_connections();
                }
                {
                    let mut st = inner.state.lock().unwrap();
                    if st.session.as_ref().map(|s| s.token) == Some(token) {
                        st.snap.phase = "reconnecting".into();
                        st.snap.reconnecting = true;
                        st.snap.reconnect_deadline_ms = grace_deadline
                            .map(|d| d.saturating_duration_since(Instant::now()).as_millis() as u64)
                            .unwrap_or(0);
                    }
                }
                inner.reconnect_deadline_set(resume_grace());
                // The loop only leaves via `break` after `resumed = true` (or
                // returns early); the initializer is kept for clarity.
                #[allow(unused_assignments)]
                let mut resumed = false;
                loop {
                    // User commands during the grace window.
                    match cmd_rx.try_recv() {
                        Ok(SessionCmd::Cancel) => {
                            cleanup_pending(&recv_ctx, &pending_dir);
                            finalize(inner, token, "cancelled", receiver_cancelled(&saved));
                            return;
                        }
                        Ok(SessionCmd::Revoke) => {
                            cleanup_pending(&recv_ctx, &pending_dir);
                            finalize(
                                inner,
                                token,
                                "failed",
                                ResultView {
                                    kind: "failed".into(),
                                    title: "Session ended".into(),
                                    message: "This trusted device was removed.".into(),
                                    reason: None,
                                    files: saved.clone(),
                                    files_delivered: saved.len() as u64,
                                    bytes_delivered: saved_bytes(&saved),
                                },
                            );
                            return;
                        }
                        Ok(_) => {}
                        Err(TryRecvError::Empty) => {}
                        Err(TryRecvError::Disconnected) => {
                            cleanup_pending(&recv_ctx, &pending_dir);
                            return;
                        }
                    }
                    // Grace expiry -> clean up and fail (doc 06 §10.3 step 8).
                    if let Some(deadline) = grace_deadline {
                        if Instant::now() >= deadline {
                            cleanup_pending(&recv_ctx, &pending_dir);
                            finalize(
                                inner,
                                token,
                                "failed",
                                receiver_failed(
                                    2013,
                                    "Transfer stopped — partial files were removed.",
                                    &saved,
                                ),
                            );
                            return;
                        }
                    }
                    // A resume candidate on the data listener?
                    if let Some(rx) = resume_rx.as_mut() {
                        if let Ok(cand) = rx.try_recv() {
                            let verdict = validate_resume_candidate(
                                &cand,
                                &session_id,
                                current_epoch,
                                grant.as_ref(),
                                &mut grace_deadline,
                            );
                            match verdict {
                                ResumeVerdict::Accepted => {
                                    if let Err((code, message)) = apply_receiver_resume(
                                        inner,
                                        token,
                                        &mut ctrl,
                                        &mut recv_ctx,
                                        &session_id,
                                        cand,
                                        &mut grant,
                                        &mut current_epoch,
                                        &mut paused,
                                        &mut reconnecting,
                                        grace_deadline,
                                        &saved,
                                        &validated,
                                    ) {
                                        cleanup_pending(&recv_ctx, &pending_dir);
                                        finalize(
                                            inner,
                                            token,
                                            "failed",
                                            receiver_failed(code, &message, &saved),
                                        );
                                        return;
                                    }
                                    resumed = true;
                                    break;
                                }
                                ResumeVerdict::GraceExpired => {
                                    cleanup_pending(&recv_ctx, &pending_dir);
                                    finalize(
                                        inner,
                                        token,
                                        "failed",
                                        receiver_failed(
                                            2013,
                                            "Transfer stopped — partial files were removed.",
                                            &saved,
                                        ),
                                    );
                                    return;
                                }
                                ResumeVerdict::Rejected => {
                                    let mut tls = cand.tls;
                                    let _ = write_raw_goaway(
                                        &mut tls,
                                        cand.epoch,
                                        GOAWAY_RESUME_FAILED,
                                    );
                                }
                            }
                        }
                    }
                    std::thread::sleep(Duration::from_millis(15));
                }
                if !resumed {
                    cleanup_pending(&recv_ctx, &pending_dir);
                    finalize(
                        inner,
                        token,
                        "failed",
                        receiver_failed(2014, "The connection was lost.", &saved),
                    );
                    return;
                }
                reconnecting = false;
                inner.reconnect_deadline_clear();
                let mut st = inner.state.lock().unwrap();
                if st.session.as_ref().map(|s| s.token) == Some(token) {
                    st.snap.reconnecting = false;
                    st.snap.reconnect_restored = true;
                }
                drop(st);
                set_phase(inner, token, if paused { "paused" } else { "transferring" });
                continue;
            }
        }
    }
}

/// Outcome of validating an incoming `ResumeAuth` candidate.
enum ResumeVerdict {
    Accepted,
    Rejected,
    GraceExpired,
}

/// Validate a resume candidate against the current receiver state (doc 06
/// §10.3 step 3). Sets `grace_deadline` on the first valid resume when no
/// disconnect was recorded yet (one-way failure case).
fn validate_resume_candidate(
    cand: &ResumeCandidate,
    session_id: &[u8; 16],
    current_epoch: u32,
    grant: Option<&ResumeGrantInfo>,
    grace_deadline: &mut Option<Instant>,
) -> ResumeVerdict {
    let Some(grant) = grant else {
        return ResumeVerdict::Rejected;
    };
    if cand.auth.session_id.as_slice() != session_id {
        return ResumeVerdict::Rejected;
    }
    if cand.auth.token_id.len() != 16 || cand.auth.mac.len() != 32 {
        return ResumeVerdict::Rejected;
    }
    let target_epoch = cand.auth.target_epoch;
    if target_epoch != current_epoch + 1 || target_epoch != grant.next_epoch {
        return ResumeVerdict::Rejected;
    }
    let mut tid = [0u8; 16];
    tid.copy_from_slice(&cand.auth.token_id);
    if tid != grant.token_id {
        return ResumeVerdict::Rejected;
    }
    // Grace window: absolute from first disconnect; set now if none recorded.
    let deadline = match grace_deadline {
        Some(d) => *d,
        None => {
            *grace_deadline = Some(Instant::now() + resume_grace());
            Instant::now() + resume_grace()
        }
    };
    if Instant::now() >= deadline {
        return ResumeVerdict::GraceExpired;
    }
    let expected = resume_auth_mac(
        &grant.secret,
        &cand.exporter_r,
        session_id,
        &grant.token_id,
        target_epoch,
    );
    let mut got = [0u8; 32];
    got.copy_from_slice(&cand.auth.mac);
    use subtle::ConstantTimeEq;
    if !bool::from(got.ct_eq(&expected)) {
        return ResumeVerdict::Rejected;
    }
    ResumeVerdict::Accepted
}

/// Apply a validated resume: consume the grant, bump the epoch, replace the
/// control connection, and send ResumeAck → ResumeGrant → DataTicketBatch →
/// TransferState (doc 06 §10.3 steps 4–5).
#[allow(clippy::too_many_arguments)]
fn apply_receiver_resume(
    inner: &EngineInner,
    _token: u64,
    ctrl: &mut CtrlConn,
    recv_ctx: &mut Option<Arc<ReceiverShared>>,
    session_id: &[u8; 16],
    cand: ResumeCandidate,
    grant: &mut Option<ResumeGrantInfo>,
    current_epoch: &mut u32,
    paused: &mut bool,
    reconnecting: &mut bool,
    grace_deadline: Option<Instant>,
    saved: &[SavedFileView],
    validated: &Option<ValidatedManifest>,
) -> Result<(), Fail> {
    let Some(old_grant) = grant.take() else {
        return Err((2009, reason_message(2009).into()));
    };
    let target_epoch = cand.auth.target_epoch;
    let Some(r) = recv_ctx.clone() else {
        return Err((2009, reason_message(2009).into()));
    };
    // Consume the old grant and retire the old epoch (revoke tickets, abort
    // old data sockets, clear streams). Pending files are kept.
    let ack_mac = resume_ack_mac(
        &old_grant.secret,
        &cand.exporter_r,
        session_id,
        &old_grant.token_id,
        target_epoch,
    );
    let resume_token_id = cand.auth.token_id.clone();
    let ResumeCandidate {
        tls,
        exporter_r: _,
        auth: _,
        epoch: _,
    } = cand;
    drop(old_grant);
    r.retire_old_epoch(target_epoch);
    *current_epoch = target_epoch;
    // Take over the control pump on the resumed connection.
    ctrl.replace_tls(tls, target_epoch, 0, 0);
    ctrl.set_read_timeout(Duration::from_millis(50));
    // Fresh grant for the next epoch.
    let fresh = new_resume_grant(target_epoch + 1).map_err(|e| (2014, e))?;
    let grace_remaining = grace_deadline
        .map(|d| d.saturating_duration_since(Instant::now()).as_millis() as u64)
        .unwrap_or(0);
    // ResumeAck (doc 06 §10.3 step 4).
    ctrl.send_now(msg::envelope::Body::ResumeAck(msg::ResumeAck {
        session_id: session_id.to_vec(),
        token_id: resume_token_id,
        new_epoch: target_epoch,
        mac: ack_mac.to_vec(),
    }))
    .map_err(|e| (2014, e))?;
    // Rotate to fresh data tickets for the new epoch.
    r.rotate_tickets().map_err(|e| (2014, e))?;
    // ResumeGrant (fresh token, same absolute grace deadline).
    ctrl.send_now(msg::envelope::Body::ResumeGrant(msg::ResumeGrant {
        token_id: fresh.token_id.to_vec(),
        secret: fresh.secret.to_vec(),
        next_epoch: fresh.next_epoch,
        grace_remaining_ms: grace_remaining as u32,
    }))
    .map_err(|e| (2014, e))?;
    // Restore the grant for future resumes.
    *grant = Some(fresh);
    // DataTicketBatch for the new epoch (same endpoint + pin).
    let batch = msg::DataTicketBatch {
        epoch: target_epoch,
        tickets: {
            let map = r.tickets.lock().unwrap();
            map.iter()
                .map(|(tid, st)| msg::DataTicket {
                    ticket_id: tid.to_vec(),
                    secret: st.secret.to_vec(),
                })
                .collect()
        },
        data_addresses: r.data_addresses.iter().map(|a| a.to_vec()).collect(),
        data_port: r.data_port as u32,
        data_cert_spki_sha256: r.data_cert_pin.to_vec(),
    };
    ctrl.send_now(msg::envelope::Body::DataTickets(batch))
        .map_err(|e| (2014, e))?;
    // TransferState describing verified/published files.
    let ts = build_transfer_state(&r);
    ctrl.send_now(msg::envelope::Body::TransferState(ts))
        .map_err(|e| (2014, e))?;
    *reconnecting = false;
    r.paused.store(*paused, Ordering::SeqCst);
    inner.activity_push("session", "A transfer resumed after a connection drop.");
    let _ = saved;
    let _ = validated;
    Ok(())
}

/// Build a `TransferState` from the receiver's current verified/published
/// state (doc 06 §10.3 step 5).
fn build_transfer_state(r: &ReceiverShared) -> msg::TransferState {
    use liora_proto::msg::PartRange;
    let mut first_incomplete = u32::MAX;
    let mut files = Vec::new();
    for &idx in &r.file_order {
        let Some(file) = r.files.get(&idx) else {
            continue;
        };
        let entry = file.entry.clone();
        if entry.kind != KIND_FILE {
            continue;
        }
        let published = file.published.load(Ordering::SeqCst);
        let verified_count = { file.parts.lock().unwrap().verified_count };
        if published {
            continue;
        }
        if first_incomplete == u32::MAX || idx < first_incomplete {
            first_incomplete = idx;
        }
        let all_verified = entry.part_count == 0 || verified_count >= entry.part_count;
        let mut verified_parts = Vec::new();
        {
            let parts = file.parts.lock().unwrap();
            let mut start: Option<u64> = None;
            let mut count = 0u64;
            for (i, h) in parts.verified.iter().enumerate() {
                if h.is_some() {
                    if start.is_none() {
                        start = Some(i as u64);
                        count = 1;
                    } else {
                        count += 1;
                    }
                } else if let Some(s) = start.take() {
                    verified_parts.push(PartRange { start: s, count });
                    count = 0;
                }
            }
            if let Some(s) = start {
                verified_parts.push(PartRange { start: s, count });
            }
        }
        files.push(msg::FileProgress {
            file_index: idx,
            status: if all_verified { 2 } else { 1 },
            verified_parts,
        });
    }
    msg::TransferState {
        first_incomplete_file: first_incomplete,
        files,
    }
}

fn handle_receiver_fatal(ctrl: &mut CtrlConn, fatal: &Fatal) {
    if let Some(file_index) = fatal.file_index {
        if let Some(status) = fatal.status {
            let _ = ctrl.send_now(msg::envelope::Body::FileVerified(msg::FileVerified {
                file_index,
                status,
            }));
        }
    }
    if fatal.goaway {
        let _ = ctrl.send_now(msg::envelope::Body::GoAway(msg::GoAway { code: 1002 }));
    } else {
        let _ = ctrl.send_now(msg::envelope::Body::Error(msg::Error {
            code: fatal.code,
            detail: String::new(),
        }));
    }
}

fn saved_bytes(saved: &[SavedFileView]) -> u64 {
    saved.iter().map(|f| f.size).sum()
}

fn manifest_error_code(e: &ProtoError) -> u32 {
    let s = e.to_string();
    if s.contains("aggregate") || s.contains("exceeds") || s.contains("total_entries") {
        2001
    } else {
        2000
    }
}

fn build_receiver_context(
    inner: &EngineInner,
    validated: &ValidatedManifest,
    session_id: [u8; 16],
    exporter_d: [u8; 32],
    out_tx: Sender<msg::envelope::Body>,
    pending_dir: &Path,
) -> Result<(Arc<ReceiverShared>, Receiver<ResumeCandidate>), String> {
    let listener = TcpListener::bind(("0.0.0.0", 0)).map_err(|e| e.to_string())?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    let cert: TlsCert = tls::generate_ephemeral_cert().map_err(|e| e.to_string())?;
    let pin = cert.spki_sha256;
    // The data listener also accepts resume control connections on ALPN
    // `liora-ctrl/1` (doc 06 §10.3).
    let server_cfg =
        tls::server_config_alpns(&cert, &[liora_crypto::ALPN_DATA, liora_crypto::ALPN_CTRL])
            .map_err(|e| e.to_string())?;
    let (resume_tx, resume_rx) = mpsc::channel::<ResumeCandidate>();

    let mut addresses: Vec<[u8; 4]> = Vec::new();
    if inner.cfg.allow_loopback_join {
        addresses.push([127, 0, 0, 1]);
    } else {
        for ip in liora_discovery::lan_interfaces().into_iter().map(|i| i.ip) {
            addresses.push(ip.octets());
        }
    }
    if addresses.is_empty() {
        return Err("no local data address available".into());
    }

    let mut tickets_map: HashMap<[u8; 16], TicketState> = HashMap::new();
    let mut seen: HashSet<[u8; 16]> = HashSet::new();
    for _ in 0..DATA_TICKETS {
        let tid = loop {
            let next = liora_crypto::rng::bytes::<16>().map_err(|e| e.to_string())?;
            if seen.insert(next) {
                break next;
            }
        };
        let secret = liora_crypto::rng::bytes::<32>().map_err(|e| e.to_string())?;
        tickets_map.insert(
            tid,
            TicketState {
                secret,
                used: false,
                created: Instant::now(),
            },
        );
    }

    let mut files: HashMap<u32, Arc<RecvFile>> = HashMap::new();
    let mut file_order = Vec::new();
    for entry in validated.entries() {
        if entry.kind != KIND_FILE {
            continue;
        }
        let pending_path = pending_dir.join(format!("part-{}.bin", entry.index));
        files.insert(
            entry.index,
            Arc::new(RecvFile {
                entry: entry.clone(),
                pending_path,
                file: Mutex::new(None),
                parts: Mutex::new(RecvParts {
                    verified: vec![None; entry.part_count as usize],
                    count: entry.part_count,
                    verified_count: 0,
                }),
                classification: Mutex::new(None),
                published: AtomicBool::new(false),
            }),
        );
        file_order.push(entry.index);
    }

    let ctx = Arc::new(ReceiverShared {
        session_id,
        exporter_d,
        out_tx,
        epoch: AtomicU32::new(0),
        reconnecting: AtomicBool::new(false),
        resume_tx,
        files,
        file_order,
        tickets: Mutex::new(tickets_map),
        active_streams: Mutex::new(HashSet::new()),
        connections: Mutex::new(Vec::new()),
        danger: Mutex::new(None),
        fatal: Mutex::new(None),
        verified_bytes: AtomicU64::new(0),
        paused: AtomicBool::new(false),
        cancelled: AtomicBool::new(false),
        stop: Arc::new(AtomicBool::new(false)),
        data_addresses: addresses,
        data_port: port,
        data_cert_pin: pin,
    });
    workers::spawn_data_listener(listener, server_cfg, ctx.clone());
    Ok((ctx, resume_rx))
}

/// Send the post-Accept `DataTicketBatch` (and, at epoch 0, the initial
/// `ResumeGrant`). `grant` is the single-use grant to advertise; `grace_ms` is
/// the remaining grace window (0 before any disconnect).
fn send_ticket_batch(
    ctrl: &mut CtrlConn,
    ctx: &ReceiverShared,
    epoch: u32,
    grant: Option<&ResumeGrantInfo>,
    grace_ms: Option<u64>,
) -> Result<(), String> {
    let mut ticket_msgs = Vec::new();
    {
        let map = ctx.tickets.lock().unwrap();
        for (tid, state) in map.iter() {
            ticket_msgs.push(msg::DataTicket {
                ticket_id: tid.to_vec(),
                secret: state.secret.to_vec(),
            });
        }
    }
    let batch = msg::DataTicketBatch {
        epoch,
        tickets: ticket_msgs,
        data_addresses: ctx.data_addresses.iter().map(|a| a.to_vec()).collect(),
        data_port: ctx.data_port as u32,
        data_cert_spki_sha256: ctx.data_cert_pin.to_vec(),
    };
    ctrl.send_now(msg::envelope::Body::DataTickets(batch))?;
    if let Some(g) = grant {
        ctrl.send_now(msg::envelope::Body::ResumeGrant(msg::ResumeGrant {
            token_id: g.token_id.to_vec(),
            secret: g.secret.to_vec(),
            next_epoch: g.next_epoch,
            grace_remaining_ms: grace_ms.unwrap_or(0) as u32,
        }))?;
    }
    Ok(())
}

fn handle_file_complete(
    ctx: &ReceiverShared,
    fc: &msg::FileComplete,
    download_root: &Path,
    layout: &str,
) -> FileOutcome {
    let Some(file) = ctx.files.get(&fc.file_index).cloned() else {
        return FileOutcome::Integrity;
    };
    let entry = file.entry.clone();
    if fc.part_count != entry.part_count || fc.size != entry.size {
        return FileOutcome::Integrity;
    }
    if file.published.load(Ordering::SeqCst) {
        let cls = classification_of(&file);
        return FileOutcome::Published(SavedFileView {
            name: workers::file_name(&entry.relative_path).to_string(),
            relative_path: entry.relative_path.clone(),
            category: cls.category.key().to_string(),
            category_dir: cls.category.dir_name().to_string(),
            size: entry.size,
            final_path: String::new(),
            mime: cls.mime.to_string(),
            blocked: false,
            as_shared: layout == "as_shared",
        });
    }
    {
        let parts = file.parts.lock().unwrap();
        edbg!(
            "handle_file_complete file={} verified_count={} part_count={}",
            fc.file_index,
            parts.verified_count,
            entry.part_count
        );
        if parts.verified_count < entry.part_count {
            return FileOutcome::Pending;
        }
    }
    let cls = classification_of(&file);
    let name = workers::file_name(&entry.relative_path);
    let (_, ext_flags, _) = storage::classify_extension(name);
    if workers::must_block_undisclosed(ext_flags, entry.declared_flags, cls.flags) {
        return FileOutcome::Danger;
    }
    let hashes: Vec<[u8; 32]> = {
        let parts = file.parts.lock().unwrap();
        let mut v = Vec::with_capacity(entry.part_count as usize);
        for h in parts.verified.iter() {
            match h {
                Some(x) => v.push(*x),
                None => return FileOutcome::Integrity,
            }
        }
        v
    };
    if hashes.len() != entry.part_count as usize {
        return FileOutcome::Integrity;
    }
    let root = transfer::file_root(&hashes, entry.part_count, entry.size);
    if fc.file_root.len() != 32 || fc.file_root != root.to_vec() {
        return FileOutcome::Integrity;
    }
    publish_file(&file, &cls, download_root, layout)
        .map(FileOutcome::Published)
        .unwrap_or(FileOutcome::Storage)
}

fn classification_of(file: &RecvFile) -> Classification {
    let cls = file.classification.lock().unwrap().clone();
    cls.unwrap_or_else(|| {
        let name = workers::file_name(&file.entry.relative_path);
        storage::classify(name, &[])
    })
}

fn publish_file(
    file: &Arc<RecvFile>,
    cls: &Classification,
    download_root: &Path,
    layout: &str,
) -> Result<SavedFileView, ()> {
    let entry = &file.entry;
    let name = workers::file_name(&entry.relative_path);
    if entry.part_count == 0 {
        storage::ensure_parent(&file.pending_path).map_err(|_| ())?;
        if !file.pending_path.exists() {
            std::fs::write(&file.pending_path, []).map_err(|_| ())?;
        }
    }
    if !file.pending_path.exists() {
        return Err(());
    }
    // `as_shared` keeps the sender's folder structure verbatim under the root;
    // the other layouts file under a category folder. Both go through
    // `sanitize_relative_path`, so a hostile manifest can never escape the root.
    let dest = if layout == "as_shared" {
        storage::destination_for_shared(download_root, &entry.relative_path)
    } else {
        storage::destination_for(download_root, cls.category, &entry.relative_path)
    }
    .map_err(|_| ())?;
    storage::ensure_parent(&dest).map_err(|_| ())?;
    let final_path = storage::unique_path(&dest);
    drop(file.file.lock().unwrap().take());
    match std::fs::rename(&file.pending_path, &final_path) {
        Ok(()) => {}
        Err(_) => {
            std::fs::copy(&file.pending_path, &final_path).map_err(|_| ())?;
            let _ = std::fs::remove_file(&file.pending_path);
        }
    }
    file.published.store(true, Ordering::SeqCst);
    Ok(SavedFileView {
        name: name.to_string(),
        relative_path: entry.relative_path.clone(),
        category: cls.category.key().to_string(),
        category_dir: cls.category.dir_name().to_string(),
        size: entry.size,
        final_path: final_path.display().to_string(),
        mime: cls.mime.to_string(),
        blocked: false,
        as_shared: layout == "as_shared",
    })
}

fn cleanup_pending(recv_ctx: &Option<Arc<ReceiverShared>>, pending_dir: &Path) {
    if let Some(r) = recv_ctx {
        r.cancelled.store(true, Ordering::SeqCst);
        r.stop.store(true, Ordering::SeqCst);
        r.shutdown_connections();
        for file in r.files.values() {
            let _ = std::fs::remove_file(&file.pending_path);
        }
    }
    let _ = std::fs::remove_dir_all(pending_dir);
}

fn create_empty_dirs(validated: Option<&ValidatedManifest>, download_root: &Path, layout: &str) {
    let Some(v) = validated else { return };
    for entry in v.dirs() {
        let Ok(rel) = storage::sanitize_relative_path(&entry.relative_path) else {
            continue;
        };
        // `as_shared` recreates the sender's directory tree verbatim under the
        // root; the other layouts nest it under the "Other" category folder.
        let dest = if layout == "as_shared" {
            download_root.join(rel)
        } else {
            download_root
                .join(storage::Category::Other.dir_name())
                .join(rel)
        };
        let _ = std::fs::create_dir_all(dest);
    }
}

fn build_manifest_view(v: &ValidatedManifest, download_root: &Path, layout: &str) -> ManifestView {
    let mut entries = Vec::new();
    let mut categories: HashMap<u32, (u32, u64)> = HashMap::new();
    let mut danger_reasons: Vec<String> = Vec::new();
    let mut dangerous = false;
    for entry in v.entries() {
        let is_dir = entry.kind == KIND_DIR;
        let name = workers::file_name(&entry.relative_path);
        let (ext_cat, ext_flags, ext_mime) = storage::classify_extension(name);
        let mut cat_id = ext_cat.map(|c| c as u32).unwrap_or(0);
        if cat_id == 0 && entry.declared_category != 0 {
            cat_id = entry.declared_category;
        }
        let cat = storage::Category::from_u32(cat_id).unwrap_or(storage::Category::Other);
        let mime = if ext_cat.is_some() {
            ext_mime.to_string()
        } else if !entry.declared_mime.is_empty() {
            entry.declared_mime.clone()
        } else {
            "application/octet-stream".to_string()
        };
        let disclosed_danger = storage::is_dangerous(ext_flags | entry.declared_flags)
            || (entry.declared_flags & !storage::FLAG_DANGEROUS_MASK) != 0;
        if !is_dir {
            if disclosed_danger {
                dangerous = true;
                let reason = danger_label(name, ext_flags | entry.declared_flags);
                if !danger_reasons.contains(&reason) {
                    danger_reasons.push(reason);
                }
            }
            let slot = categories.entry(cat as u32).or_insert((0, 0));
            slot.0 += 1;
            slot.1 += entry.size;
        }
        if entries.len() < MANIFEST_VIEW_CAP {
            entries.push(ManifestEntryView {
                index: entry.index,
                relative_path: entry.relative_path.clone(),
                is_dir,
                size: entry.size,
                category: cat.key().to_string(),
                mime,
                dangerous: disclosed_danger && !is_dir,
            });
        }
    }
    let mut category_counts: Vec<CategoryCount> = categories
        .into_iter()
        .map(|(id, (files, bytes))| {
            let cat = storage::Category::from_u32(id).unwrap_or(storage::Category::Other);
            CategoryCount {
                category: cat.key().to_string(),
                category_dir: cat.dir_name().to_string(),
                files,
                bytes,
            }
        })
        .collect();
    category_counts.sort_by(|a, b| a.category.cmp(&b.category));
    let total_bytes = v.total_bytes();
    // Disk-space preflight: probe the destination filesystem. `None` means the
    // free space could not be read, in which case we never claim a problem.
    let free_bytes = storage::disk::free_space(download_root);
    let insufficient_space = match free_bytes {
        Some(free) => free < total_bytes,
        None => false,
    };
    ManifestView {
        total_files: v.files().count() as u32,
        total_dirs: v.dirs().count() as u32,
        total_bytes,
        entries,
        dangerous,
        danger_reasons,
        categories: category_counts,
        destination_hint: if layout == "single_folder" {
            format!(
                "Files are saved into category folders inside {}",
                download_root.display()
            )
        } else {
            format!(
                "Files are sorted into category folders under {}",
                download_root.display()
            )
        },
        free_bytes,
        insufficient_space,
    }
}

fn danger_label(name: &str, flags: u32) -> String {
    let ext = name
        .rsplit('.')
        .next()
        .filter(|e| e.len() < 16)
        .unwrap_or("file")
        .to_ascii_lowercase();
    let kind = if flags & storage::FLAG_ACTIVE_CONTENT != 0 {
        "active content"
    } else if flags & storage::FLAG_DANGEROUS_EXECUTABLE != 0 {
        "executable"
    } else if flags & storage::FLAG_DANGEROUS_INSTALLER != 0 {
        "installer"
    } else if flags & storage::FLAG_DANGEROUS_SCRIPT != 0 {
        "script"
    } else if flags & storage::FLAG_DANGEROUS_DOCUMENT != 0 {
        "macro document"
    } else if flags & storage::FLAG_DANGEROUS_DISK_IMAGE != 0 {
        "disk image"
    } else {
        "risky file"
    };
    format!("{kind} (.{})", ext)
}

fn receiver_completed(saved: &[SavedFileView], files: u64, bytes: u64) -> ResultView {
    ResultView {
        kind: "completed".into(),
        title: "Received".into(),
        message: format!(
            "{} file{} arrived safely and {} ready to use.",
            files,
            if files == 1 { "" } else { "s" },
            if files == 1 { "is" } else { "are" }
        ),
        reason: None,
        files: saved.to_vec(),
        files_delivered: files,
        bytes_delivered: bytes,
    }
}

fn receiver_declined() -> ResultView {
    ResultView {
        kind: "declined".into(),
        title: "Transfer declined".into(),
        message: "No files were saved. The sender was told you declined.".into(),
        reason: Some(2012),
        files: Vec::new(),
        files_delivered: 0,
        bytes_delivered: 0,
    }
}

fn receiver_cancelled(saved: &[SavedFileView]) -> ResultView {
    ResultView {
        kind: "cancelled".into(),
        title: "Transfer cancelled".into(),
        message: if saved.is_empty() {
            "The transfer was cancelled. No files were saved.".into()
        } else {
            format!(
                "The transfer was cancelled. {} file{} were already saved.",
                saved.len(),
                if saved.len() == 1 { " was" } else { "s were" }
            )
        },
        reason: Some(2011),
        files: saved.to_vec(),
        files_delivered: saved.len() as u64,
        bytes_delivered: saved_bytes(saved),
    }
}

fn receiver_failed(code: u32, message: &str, saved: &[SavedFileView]) -> ResultView {
    ResultView {
        kind: "failed".into(),
        title: "Transfer failed".into(),
        message: message.to_string(),
        reason: Some(code),
        files: saved.to_vec(),
        files_delivered: saved.len() as u64,
        bytes_delivered: saved_bytes(saved),
    }
}

// ---------------------------------------------------------------------------
// LAN Radar
// ---------------------------------------------------------------------------

fn start_radar(inner: Arc<EngineInner>) -> Result<(), String> {
    {
        let st = inner.state.lock().unwrap();
        if st.snap.radar.scanning {
            return Ok(());
        }
    }
    let Some(iface) = liora_radar::default_interface() else {
        let mut st = inner.state.lock().unwrap();
        st.snap.radar = RadarView {
            scanning: false,
            iface: String::new(),
            cidr: String::new(),
            total: 0,
            probed: 0,
            hosts: Vec::new(),
            error: Some("No local network interface was found.".into()),
        };
        return Ok(());
    };
    let total = liora_radar::candidate_hosts(&iface).len();
    let prefix = u32::from(iface.netmask).leading_ones();
    let base_ip = Ipv4Addr::from(u32::from(iface.ip) & u32::from(iface.netmask));
    let cidr = format!("{base_ip}/{prefix}");
    {
        let mut st = inner.state.lock().unwrap();
        st.snap.radar = RadarView {
            scanning: true,
            iface: iface.name.clone(),
            cidr,
            total,
            probed: 0,
            hosts: Vec::new(),
            error: None,
        };
    }
    let cancel = Arc::new(AtomicBool::new(false));
    {
        let mut st = inner.state.lock().unwrap();
        st.radar_stop = Some(cancel.clone());
    }
    let cancel2 = cancel.clone();
    std::thread::Builder::new()
        .name("liora-radar".into())
        .spawn(move || {
            let inner_p = inner.clone();
            let progress = move |done: usize, total: usize| {
                let mut st = inner_p.state.lock().unwrap();
                st.snap.radar.probed = done;
                st.snap.radar.total = total;
            };
            let inner_f = inner.clone();
            let found = move |host: liora_radar::RadarHost| {
                let mut st = inner_f.state.lock().unwrap();
                st.snap.radar.hosts.push(RadarHostView {
                    ip: host.ip.to_string(),
                    open_ports: host.open_ports.clone(),
                    hints: host.hints.clone(),
                });
            };
            let summary = liora_radar::scan(&iface, cancel2, &progress, &found);
            let mut st = inner.state.lock().unwrap();
            st.snap.radar.scanning = false;
            st.snap.radar.total = summary.total;
            st.snap.radar.probed = summary.probed;
            st.snap.radar.hosts = summary
                .hosts
                .iter()
                .map(|h| RadarHostView {
                    ip: h.ip.to_string(),
                    open_ports: h.open_ports.clone(),
                    hints: h.hints.clone(),
                })
                .collect();
            st.radar_stop = None;
        })
        .map_err(|e| e.to_string())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_cfg(tag: &str, discovery: bool) -> EngineConfig {
        let base =
            std::env::temp_dir().join(format!("liora-engine-test-{}-{}", tag, std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        EngineConfig {
            data_dir: base.join("data"),
            download_root: base.join("downloads"),
            alias: Some("Test Device".into()),
            discovery,
            listen_port: 0,
            allow_loopback_join: false,
            layout: "categories".into(),
            root_override: None,
        }
    }

    #[test]
    fn idle_device_is_discoverable_when_discovery_is_enabled() {
        let eng = Engine::new(temp_cfg("idle-discoverable", true)).expect("engine");
        let snap = eng.snapshot();
        assert_eq!(snap.phase, "idle");
        assert!(snap.discoverable, "idle device should advertise available");
        let advert = eng.inner.advert.lock().unwrap().clone().expect("advert");
        assert_eq!(advert.role, "available");
        assert!(!advert.offer);
        assert_eq!(advert.port, 0);
        assert!(!advert.addresses.is_empty() || liora_discovery::lan_interfaces().is_empty());
        eng.shutdown();
    }

    #[test]
    fn idle_device_is_hidden_when_discovery_is_disabled() {
        let eng = Engine::new(temp_cfg("idle-hidden", false)).expect("engine");
        let snap = eng.snapshot();
        assert_eq!(snap.phase, "idle");
        assert!(!snap.discoverable);
        assert!(eng.inner.advert.lock().unwrap().is_none());
        eng.shutdown();
    }

    #[test]
    fn resume_macs_are_domain_separated_and_epoch_bound() {
        let secret = [7u8; 32];
        let exporter_r = [3u8; 32];
        let session_id = [9u8; 16];
        let token_id = [5u8; 16];
        let a1 = resume_auth_mac(&secret, &exporter_r, &session_id, &token_id, 1);
        let a2 = resume_auth_mac(&secret, &exporter_r, &session_id, &token_id, 2);
        // Different epochs produce different auth MACs.
        assert_ne!(a1, a2);
        // Auth and ack MACs differ even for the same inputs (domain separation).
        let k1 = resume_ack_mac(&secret, &exporter_r, &session_id, &token_id, 1);
        assert_ne!(a1, k1);
        // A different exporter (different TLS connection) changes the MAC.
        let other_exporter = [4u8; 32];
        let a3 = resume_auth_mac(&secret, &other_exporter, &session_id, &token_id, 1);
        assert_ne!(a1, a3);
    }

    #[test]
    fn resume_grant_tokens_are_unique() {
        let g1 = new_resume_grant(1).unwrap();
        let g2 = new_resume_grant(1).unwrap();
        assert_ne!(g1.token_id, g2.token_id);
        assert_ne!(g1.secret, g2.secret);
        assert_eq!(g1.next_epoch, 1);
    }

    /// Build a `ResumeCandidate` whose TLS field is a dummy un-handshaked
    /// stream. `validate_resume_candidate` only inspects the auth fields.
    fn resume_candidate(
        session_id: [u8; 16],
        token_id: [u8; 16],
        target_epoch: u32,
        mac: [u8; 32],
        exporter_r: [u8; 32],
    ) -> ResumeCandidate {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let addr = listener.local_addr().unwrap();
        let sock = std::net::TcpStream::connect(addr).unwrap();
        let _peer = listener.accept().unwrap();
        let (cfg, _obs) = tls::client_config(None, liora_crypto::ALPN_CTRL).unwrap();
        let conn = tls::client_connection(cfg).unwrap();
        ResumeCandidate {
            tls: TlsConn::client(conn, sock),
            exporter_r,
            auth: msg::ResumeAuth {
                session_id: session_id.to_vec(),
                token_id: token_id.to_vec(),
                target_epoch,
                mac: mac.to_vec(),
            },
            epoch: 0,
        }
    }

    #[test]
    fn resume_candidate_validation_checks_mac_token_epoch_and_grace() {
        let session_id = [9u8; 16];
        let exporter_r = [3u8; 32];
        let grant = new_resume_grant(1).unwrap();
        let good_mac = resume_auth_mac(&grant.secret, &exporter_r, &session_id, &grant.token_id, 1);

        // Missing grant -> rejected.
        let mut grace = None;
        let cand = resume_candidate(session_id, grant.token_id, 1, good_mac, exporter_r);
        assert!(matches!(
            validate_resume_candidate(&cand, &session_id, 0, None, &mut grace),
            ResumeVerdict::Rejected
        ));
        assert!(grace.is_none());

        // Wrong session id / token id / epoch are all rejected.
        let mut bad_session = session_id;
        bad_session[0] ^= 0xff;
        let cand = resume_candidate(bad_session, grant.token_id, 1, good_mac, exporter_r);
        assert!(matches!(
            validate_resume_candidate(&cand, &session_id, 0, Some(&grant), &mut grace),
            ResumeVerdict::Rejected
        ));
        let mut bad_token = grant.token_id;
        bad_token[0] ^= 0xff;
        let cand = resume_candidate(session_id, bad_token, 1, good_mac, exporter_r);
        assert!(matches!(
            validate_resume_candidate(&cand, &session_id, 0, Some(&grant), &mut grace),
            ResumeVerdict::Rejected
        ));
        let cand = resume_candidate(session_id, grant.token_id, 2, good_mac, exporter_r);
        assert!(matches!(
            validate_resume_candidate(&cand, &session_id, 0, Some(&grant), &mut grace),
            ResumeVerdict::Rejected
        ));

        // A forged MAC with the right token/epoch is rejected and does not
        // return Accepted.
        let mut bad_mac = good_mac;
        bad_mac[0] ^= 0xff;
        let cand = resume_candidate(session_id, grant.token_id, 1, bad_mac, exporter_r);
        grace = None;
        assert!(matches!(
            validate_resume_candidate(&cand, &session_id, 0, Some(&grant), &mut grace),
            ResumeVerdict::Rejected
        ));

        // A valid candidate is accepted and starts the absolute grace window.
        let cand = resume_candidate(session_id, grant.token_id, 1, good_mac, exporter_r);
        grace = None;
        assert!(matches!(
            validate_resume_candidate(&cand, &session_id, 0, Some(&grant), &mut grace),
            ResumeVerdict::Accepted
        ));
        let deadline = grace.expect("grace deadline recorded");
        assert!(deadline > Instant::now());

        // Replay after the epoch moved on: the old token/epoch grant is gone.
        let next_grant = new_resume_grant(2).unwrap();
        assert!(matches!(
            validate_resume_candidate(&cand, &session_id, 1, Some(&next_grant), &mut grace),
            ResumeVerdict::Rejected
        ));

        // Expired absolute grace window -> GraceExpired even with a valid MAC.
        let fresh_grant = new_resume_grant(1).unwrap();
        let fresh_mac = resume_auth_mac(
            &fresh_grant.secret,
            &exporter_r,
            &session_id,
            &fresh_grant.token_id,
            1,
        );
        let cand = resume_candidate(session_id, fresh_grant.token_id, 1, fresh_mac, exporter_r);
        let mut expired = Some(Instant::now() - Duration::from_millis(5));
        assert!(matches!(
            validate_resume_candidate(&cand, &session_id, 0, Some(&fresh_grant), &mut expired),
            ResumeVerdict::GraceExpired
        ));
    }

    fn add_direct_trust(eng: &Engine, alias: &str) -> String {
        let seed = 21u8;
        let id = liora_crypto::identity::IdentitySecrets::from_seeds(
            &[seed; 32],
            &[seed.wrapping_mul(5); 32],
        )
        .public();
        let entry = TrustStore::entry_from_identity(&id, alias, "amber-fox-21", 1);
        let entry_id = entry.id.clone();
        {
            let mut trust = eng.inner.trust.lock().unwrap();
            trust.add(entry);
            trust.save(&eng.inner.cfg.data_dir).unwrap();
        }
        eng.inner.refresh_trust_snapshot();
        entry_id
    }

    #[test]
    fn armed_trusted_receive_disarms_on_background_offer_forget_and_disconnect() {
        let eng = Engine::new(temp_cfg("trusted-disarm", false)).expect("engine");
        let entry_id = add_direct_trust(&eng, "Quiet Phone");
        assert_eq!(eng.snapshot().trusted_devices.len(), 1);

        // Arm -> armed.
        HarnessCmd::ok(&eng, json!({ "cmd": "arm_trusted_receive" }));
        assert!(eng.snapshot().trusted_receive.armed);
        assert!(eng.snapshot().trusted_receive.port != 0);

        // Leaving the foreground auto-disarms.
        HarnessCmd::ok(&eng, json!({ "cmd": "set_foreground", "active": false }));
        assert!(!eng.snapshot().trusted_receive.armed);
        HarnessCmd::ok(&eng, json!({ "cmd": "set_foreground", "active": true }));

        // User stop.
        HarnessCmd::ok(&eng, json!({ "cmd": "arm_trusted_receive" }));
        assert!(eng.snapshot().trusted_receive.armed);
        HarnessCmd::ok(&eng, json!({ "cmd": "stop_trusted_receive" }));
        assert!(!eng.snapshot().trusted_receive.armed);

        // Opening a pairing offer disarms armed trusted receive.
        HarnessCmd::ok(&eng, json!({ "cmd": "arm_trusted_receive" }));
        HarnessCmd::ok(&eng, json!({ "cmd": "start_offer", "role": "receiver" }));
        assert!(!eng.snapshot().trusted_receive.armed);
        HarnessCmd::ok(&eng, json!({ "cmd": "cancel_offer" }));

        // Disconnect-all disarms.
        HarnessCmd::ok(&eng, json!({ "cmd": "arm_trusted_receive" }));
        HarnessCmd::ok(&eng, json!({ "cmd": "disconnect_all" }));
        assert!(!eng.snapshot().trusted_receive.armed);

        // Arm then forget the only trusted device -> disarmed, can't re-arm.
        HarnessCmd::ok(&eng, json!({ "cmd": "arm_trusted_receive" }));
        HarnessCmd::ok(&eng, json!({ "cmd": "forget_peer", "id": entry_id }));
        let snap = eng.snapshot();
        assert!(!snap.trusted_receive.armed);
        assert!(snap.trusted_devices.is_empty());
        let err = HarnessCmd::err(&eng, json!({ "cmd": "arm_trusted_receive" }));
        assert!(err.contains("Trust a device"), "unexpected error: {err}");

        eng.shutdown();
    }

    #[test]
    fn persistent_trusted_receive_arms_and_persists_flag() {
        let cfg = temp_cfg("trusted-always", false);
        let data_dir = cfg.data_dir.clone();
        let eng = Engine::new(cfg.clone()).expect("engine");
        add_direct_trust(&eng, "Quiet Phone");

        // Enabling always-receive arms immediately, persistent, with no countdown.
        HarnessCmd::ok(
            &eng,
            json!({ "cmd": "set_trusted_receive_always", "enabled": true }),
        );
        let snap = eng.snapshot();
        assert!(snap.trusted_receive.armed);
        assert!(snap.trusted_receive.persistent);
        assert_eq!(snap.trusted_receive.expires_in_ms, 0);

        // The mode is persisted to settings.json.
        let raw = std::fs::read_to_string(data_dir.join("settings.json")).unwrap();
        let v: serde_json::Value = serde_json::from_str(&raw).unwrap();
        assert_eq!(
            v["trusted_receive_always"],
            json!(true),
            "flag not persisted: {raw}"
        );

        // An explicit stop disarms AND turns the mode off; tick must not re-arm.
        HarnessCmd::ok(&eng, json!({ "cmd": "stop_trusted_receive" }));
        assert!(!eng.snapshot().trusted_receive.armed);
        eng.tick();
        assert!(
            !eng.snapshot().trusted_receive.armed,
            "stop must clear the mode"
        );
        let raw = std::fs::read_to_string(data_dir.join("settings.json")).unwrap();
        let v: serde_json::Value = serde_json::from_str(&raw).unwrap();
        assert_eq!(
            v["trusted_receive_always"],
            json!(false),
            "flag should be false after stop: {raw}"
        );

        eng.shutdown();
    }

    #[test]
    fn persistent_trusted_receive_rearms_on_foreground_and_restart() {
        let cfg = temp_cfg("trusted-always-rearm", false);
        let data_dir = cfg.data_dir.clone();
        let eng = Engine::new(cfg.clone()).expect("engine");
        add_direct_trust(&eng, "Quiet Phone");
        HarnessCmd::ok(
            &eng,
            json!({ "cmd": "set_trusted_receive_always", "enabled": true }),
        );
        assert!(eng.snapshot().trusted_receive.armed);

        // Backgrounding disarms (safety invariant)...
        HarnessCmd::ok(&eng, json!({ "cmd": "set_foreground", "active": false }));
        eng.tick();
        assert!(!eng.snapshot().trusted_receive.armed);
        // ...and returning to the foreground re-arms automatically.
        HarnessCmd::ok(&eng, json!({ "cmd": "set_foreground", "active": true }));
        eng.tick();
        let snap = eng.snapshot();
        assert!(snap.trusted_receive.armed);
        assert!(snap.trusted_receive.persistent);
        eng.shutdown();

        // A fresh engine restores the mode and re-arms on its first tick
        // (`snapshot()` drives `tick`, exactly as the platform poll does).
        let eng2 = Engine::new(cfg).expect("reload");
        let snap = eng2.snapshot();
        assert!(snap.trusted_receive.armed, "mode should restore + re-arm");
        assert!(snap.trusted_receive.persistent);
        eng2.shutdown();
        let _ = data_dir;
    }

    #[test]
    fn persistent_trusted_receive_fails_closed_without_devices() {
        // Always-receive on with an empty trust store must NOT arm a listener.
        let eng = Engine::new(temp_cfg("trusted-always-empty", false)).expect("engine");
        HarnessCmd::ok(
            &eng,
            json!({ "cmd": "set_trusted_receive_always", "enabled": true }),
        );
        eng.tick();
        assert!(!eng.snapshot().trusted_receive.armed);
        eng.shutdown();
    }

    #[test]
    fn per_device_auto_accept_opt_in_persist_and_cleanup() {
        let eng = Engine::new(temp_cfg("auto-accept", false)).expect("engine");
        let id = add_direct_trust(&eng, "Studio Laptop");
        let settings_path = eng.inner.cfg.data_dir.join("settings.json");

        // An unknown device can never be opted in.
        let err = HarnessCmd::err(
            &eng,
            json!({ "cmd": "set_device_auto_accept", "device_id": "nope", "enabled": true }),
        );
        assert!(err.contains("trusted"), "unexpected error: {err}");

        // Opt in -> the snapshot reflects it and settings.json persists it.
        HarnessCmd::ok(
            &eng,
            json!({ "cmd": "set_device_auto_accept", "device_id": id, "enabled": true }),
        );
        let dev = eng
            .snapshot()
            .trusted_devices
            .iter()
            .find(|d| d.id == id)
            .expect("device present")
            .clone();
        assert!(dev.auto_accept, "auto_accept should be on after opt-in");
        let v: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&settings_path).unwrap()).unwrap();
        assert!(
            v["auto_accept_device_ids"]
                .as_array()
                .unwrap()
                .iter()
                .any(|x| x == &json!(id)),
            "id not persisted: {v}"
        );

        // Toggle off -> snapshot false and removed from settings.
        HarnessCmd::ok(
            &eng,
            json!({ "cmd": "set_device_auto_accept", "device_id": id, "enabled": false }),
        );
        let dev = eng
            .snapshot()
            .trusted_devices
            .iter()
            .find(|d| d.id == id)
            .expect("device present")
            .clone();
        assert!(!dev.auto_accept, "auto_accept should be off after toggle");

        // Opt in again, then forget the device -> the id is cleaned up.
        HarnessCmd::ok(
            &eng,
            json!({ "cmd": "set_device_auto_accept", "device_id": id, "enabled": true }),
        );
        HarnessCmd::ok(&eng, json!({ "cmd": "forget_peer", "id": id }));
        let v: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&settings_path).unwrap()).unwrap();
        assert!(
            v["auto_accept_device_ids"].as_array().unwrap().is_empty(),
            "stale id left behind: {v}"
        );

        eng.shutdown();
    }

    #[test]
    fn tampered_trust_store_fails_closed_on_startup() {
        let cfg = temp_cfg("trusted-tamper", false);
        let data_dir = cfg.data_dir.clone();
        let eng = Engine::new(cfg.clone()).expect("engine");
        add_direct_trust(&eng, "Laptop");
        // Arm once to prove it works before tampering.
        HarnessCmd::ok(&eng, json!({ "cmd": "arm_trusted_receive" }));
        eng.shutdown();

        // Tamper with the stored alias; the keyed HMAC tag no longer matches.
        let path = data_dir.join("trust.json");
        let raw = std::fs::read_to_string(&path).unwrap();
        std::fs::write(&path, raw.replace("Laptop", "Evil")).unwrap();

        let eng2 = Engine::new(cfg).expect("engine reload");
        let snap = eng2.snapshot();
        assert!(snap.trust_warning.is_some(), "warning surfaced");
        assert!(snap.trusted_devices.is_empty(), "entries fail closed");
        assert!(snap.security.trust_warning.is_some());
        let err = HarnessCmd::err(&eng2, json!({ "cmd": "arm_trusted_receive" }));
        assert!(
            err.to_lowercase().contains("integrity"),
            "unexpected error: {err}"
        );
        // Trusted-only blocks new offers while the store is untrusted.
        HarnessCmd::ok(&eng2, json!({ "cmd": "set_trusted_only", "enabled": true }));
        let err = HarnessCmd::err(&eng2, json!({ "cmd": "start_offer", "role": "receiver" }));
        assert!(
            err.to_lowercase().contains("trusted-only"),
            "unexpected error: {err}"
        );
        eng2.shutdown();
    }

    #[test]
    fn storage_layout_persists_and_validates() {
        let cfg = temp_cfg("storage-layout", false);
        let data_dir = cfg.data_dir.clone();
        let chosen = data_dir.join("chosen-root");
        let eng = Engine::new(cfg.clone()).expect("engine");
        assert_eq!(eng.snapshot().storage_layout, "categories");

        HarnessCmd::ok(
            &eng,
            json!({ "cmd": "set_storage", "layout": "single_folder", "root": chosen.to_string_lossy() }),
        );
        let snap = eng.snapshot();
        assert_eq!(snap.storage_layout, "single_folder");
        assert_eq!(PathBuf::from(&snap.download_root), chosen);
        assert_eq!(snap.security.storage_layout, "single_folder");
        assert!(chosen.is_dir());
        let err = HarnessCmd::err(&eng, json!({ "cmd": "set_storage", "layout": "bogus" }));
        assert!(err.contains("layout"), "unexpected error: {err}");
        eng.shutdown();

        // Persisted layout is reloaded by a fresh engine on the same data dir.
        let eng2 = Engine::new(cfg).expect("engine reload");
        assert_eq!(eng2.snapshot().storage_layout, "single_folder");
        eng2.shutdown();
    }

    #[test]
    fn as_shared_layout_accepted_and_persisted() {
        let cfg = temp_cfg("storage-as-shared", false);
        let eng = Engine::new(cfg.clone()).expect("engine");

        HarnessCmd::ok(&eng, json!({ "cmd": "set_storage", "layout": "as_shared" }));
        assert_eq!(eng.snapshot().storage_layout, "as_shared");
        eng.shutdown();

        // A persisted `as_shared` layout is reloaded by a fresh engine.
        let eng2 = Engine::new(cfg).expect("reload");
        assert_eq!(eng2.snapshot().storage_layout, "as_shared");
        eng2.shutdown();

        // An unknown layout is still rejected.
        let eng3 = Engine::new(temp_cfg("storage-as-shared-bad", false)).expect("engine");
        let err = HarnessCmd::err(&eng3, json!({ "cmd": "set_storage", "layout": "flat" }));
        assert!(err.contains("layout"), "unexpected error: {err}");
        eng3.shutdown();
    }

    #[test]
    fn storage_root_persists_and_override_wins() {
        let cfg = temp_cfg("storage-root", false);
        let data_dir = cfg.data_dir.clone();
        let chosen = data_dir.join("chosen-root");
        let other = data_dir.join("other-root");
        let override_root = data_dir.join("override-root");

        let eng = Engine::new(cfg.clone()).expect("engine");
        HarnessCmd::ok(
            &eng,
            json!({ "cmd": "set_storage", "layout": "categories", "root": chosen.to_string_lossy() }),
        );
        assert_eq!(PathBuf::from(&eng.snapshot().download_root), chosen);
        eng.shutdown();

        // A fresh engine with a *different* platform default must restore the
        // user's persisted root instead of reverting to its default.
        let mut cfg2 = cfg.clone();
        cfg2.download_root = other.clone();
        let eng2 = Engine::new(cfg2).expect("reload");
        assert_eq!(PathBuf::from(&eng2.snapshot().download_root), chosen);
        eng2.shutdown();

        // An explicit root_override (Android direct-to-Downloads mode) beats
        // the persisted root.
        let mut cfg3 = cfg.clone();
        cfg3.download_root = other;
        cfg3.root_override = Some(override_root.clone());
        let eng3 = Engine::new(cfg3).expect("reload override");
        assert_eq!(PathBuf::from(&eng3.snapshot().download_root), override_root);
        eng3.shutdown();
    }

    #[test]
    fn invalid_persisted_root_falls_back_to_default() {
        let cfg = temp_cfg("storage-invalid-root", false);
        // A regular file blocks recreation of the persisted root's path, so
        // the persisted root is unusable and the platform default must win.
        std::fs::create_dir_all(&cfg.data_dir).unwrap();
        let blocker = cfg.data_dir.join("blocker");
        std::fs::write(&blocker, b"x").unwrap();
        let bad_root = blocker.join("sub");
        let settings = serde_json::json!({
            "layout": "categories",
            "bandwidth_bps": 0,
            "download_root": bad_root.to_string_lossy(),
        });
        std::fs::write(cfg.data_dir.join("settings.json"), settings.to_string()).unwrap();

        let default_root = cfg.download_root.clone();
        let eng = Engine::new(cfg).expect("engine");
        assert_eq!(PathBuf::from(&eng.snapshot().download_root), default_root);
        eng.shutdown();
    }

    /// Small command helper (the integration harness lives in tests/).
    struct HarnessCmd;
    impl HarnessCmd {
        fn ok(eng: &Engine, cmd: Value) -> Value {
            let raw = eng.command_json(&cmd.to_string());
            let v: Value = serde_json::from_str(&raw).unwrap();
            assert_eq!(
                v.get("ok").and_then(Value::as_bool),
                Some(true),
                "command {cmd} failed: {raw}"
            );
            v
        }
        fn err(eng: &Engine, cmd: Value) -> String {
            let raw = eng.command_json(&cmd.to_string());
            let v: Value = serde_json::from_str(&raw).unwrap();
            assert_eq!(
                v.get("ok").and_then(Value::as_bool),
                Some(false),
                "command {cmd} unexpectedly succeeded: {raw}"
            );
            v.get("error")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string()
        }
    }
}
