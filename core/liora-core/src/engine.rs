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

use std::collections::{HashMap, HashSet};
use std::net::{IpAddr, Ipv4Addr, TcpListener};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use liora_crypto::code as codec;
use liora_crypto::qr::{self, HostRole, PairUri};
use liora_crypto::tls::{self, TlsCert};
use liora_crypto::{EXPORTER_LABEL_DATA, MODE_CODE, MODE_QR, ROLE_HOST_RECEIVER, ROLE_HOST_SENDER};
use liora_discovery::{Advert, DiscoveryHandle, Peer};
use liora_proto::manifest::{ManifestAssembler, ValidatedManifest, KIND_DIR, KIND_FILE};
use liora_proto::msg;
use liora_proto::ProtoError;
use liora_storage::{self as storage, Classification};
use liora_transfer::{self as transfer, chunk_manifest, SourceManifest};
use serde_json::{json, Value};
use zeroize::Zeroize;

use crate::handshake::{self, host_handshake, JoinError, Offer, OfferSlot, SessionInfo, LOCAL_CAPS};
use crate::identity::DeviceIdentity;
use crate::model::*;
use crate::tlsconn::{CtrlConn, TlsConn};
use crate::workers::{
    self, Fatal, RecvFile, RecvParts, ReceiverShared, SenderCtx, TicketState,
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
        })
    }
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
    thread: Option<JoinHandle<()>>,
}

struct State {
    snap: Snapshot,
    offer: Option<OfferRuntime>,
    session: Option<SessionRuntime>,
    outgoing: Option<SourceManifest>,
    next_token: u64,
    radar_stop: Option<Arc<AtomicBool>>,
}

/// Shared engine internals, referenced by every background thread.
struct EngineInner {
    cfg: EngineConfig,
    identity: Arc<DeviceIdentity>,
    state: Mutex<State>,
    advert: Arc<Mutex<Option<Advert>>>,
    peers: Arc<Mutex<HashMap<String, Peer>>>,
    discovery: Mutex<Option<DiscoveryHandle>>,
    disc_id: String,
    lan_cache: Mutex<(Instant, Vec<Ipv4Addr>)>,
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

/// Terminal failure raised inside a session body: `(reason_code, message)`.
type Fail = (u32, String);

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
        let snap = Snapshot {
            phase: "idle".into(),
            local_alias: alias,
            download_root: cfg.download_root.display().to_string(),
            discoverable: false,
            ..Default::default()
        };
        let inner = Arc::new(EngineInner {
            cfg,
            identity: Arc::new(identity),
            state: Mutex::new(State {
                snap,
                offer: None,
                session: None,
                outgoing: None,
                next_token: 1,
                radar_stop: None,
            }),
            advert: Arc::new(Mutex::new(None)),
            peers: Arc::new(Mutex::new(HashMap::new())),
            discovery: Mutex::new(None),
            disc_id: liora_discovery::random_discovery_id(),
            lan_cache: Mutex::new((Instant::now() - Duration::from_secs(10), Vec::new())),
        });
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
                        ov.expires_in_ms = deadline.saturating_duration_since(now).as_millis() as u64;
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
                })
                .collect();
            v.sort_by(|a, b| a.name.cmp(&b.name));
            v
        };
        st.snap.peers = peers;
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
        let identity = self.inner.identity.clone();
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
        let identity = self.inner.identity.clone();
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
                        if tls_conn.finish_handshake(Duration::from_millis(5000)).is_err() {
                            return;
                        }
                        if tls_conn.alpn() != Some(liora_crypto::ALPN_CTRL) {
                            return;
                        }
                        match host_handshake(tls_conn, &inner2.identity, cert_hash, &slot2) {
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
// Session installation
// ---------------------------------------------------------------------------

fn start_session_thread(inner: &Arc<EngineInner>, info: SessionInfo) -> Result<(), String> {
    let (token, outgoing, session_id, is_sender) = {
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
        st.snap.phase = "connecting".into();
        st.snap.local_role = if is_sender { "sender" } else { "receiver" }.into();
        st.snap.peer_alias = None;
        st.snap.phrase = Some(phrase);
        st.snap.mode = Some(mode);
        st.snap.session_id_short = Some(short);
        st.snap.error = None;
        st.snap.result = None;
        st.snap.manifest = None;
        st.snap.offer = None;
        st.snap.offer_locked = false;
        st.snap.progress = Some(ProgressView::default());
        (token, outgoing, session_id, is_sender)
    };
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

struct TicketBatchInfo {
    tickets: Vec<(Vec<u8>, Vec<u8>)>,
    addresses: Vec<Ipv4Addr>,
    port: u16,
    pin: [u8; 32],
}

fn validate_ticket_batch(batch: &msg::DataTicketBatch, allow_loopback: bool) -> Result<TicketBatchInfo, Fail> {
    if batch.epoch != 0 {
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
    let ctx = SenderCtx::new(manifest.clone());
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
            finalize(inner, token, "failed", failed_result(2014, &e.to_string(), &manifest));
            return;
        }
    };

    let total_files = manifest.begin.total_files;
    let total_bytes = manifest.begin.total_bytes;

    // Send the manifest.
    let mut begin = manifest.begin;
    begin.capabilities = LOCAL_CAPS;
    edbg!("sender: sending ManifestBegin entries={} bytes={}", manifest.entries.len(), total_bytes);
    if ctrl
        .send_now(msg::envelope::Body::ManifestBegin(begin))
        .is_err()
    {
        edbg!("sender: ManifestBegin send failed");
        finalize(inner, token, "failed", failed_result(2014, "The connection was lost.", &manifest));
        return;
    }
    for entries in chunk_manifest(&manifest.entries) {
        if ctrl
            .send_now(msg::envelope::Body::ManifestChunk(msg::ManifestChunk { entries }))
            .is_err()
        {
            edbg!("sender: ManifestChunk send failed");
            finalize(inner, token, "failed", failed_result(2014, "The connection was lost.", &manifest));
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
    let mut workers_spawned = false;
    let mut accepted = false;
    let mut session_ok_sent = false;
    let mut verified_count = 0u32;
    let mut paused = false;
    let mut last_progress = Instant::now();
    let mut last_done = 0u64;
    let mut last_speed_t = Instant::now();
    let mut bps = 0u64;

    loop {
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
            finalize(inner, token, "failed", failed_result(code, reason_message(code), &manifest));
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
            if ctrl.send_now(msg::envelope::Body::FileComplete(fc)).is_err() {
                finalize(inner, token, "failed", failed_result(2014, "The connection was lost.", &manifest));
                return;
            }
        }

        // All files verified -> tell the receiver we are done (once).
        if !session_ok_sent && accepted && (total_files == 0 || verified_count >= total_files) {
            edbg!("sender: all {} files verified -> SessionComplete OK", total_files);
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
                bps = ((done.saturating_sub(last_done)) as f64 / dt) as u64;
                last_done = done;
                last_speed_t = now;
            }
            let percent = if total_bytes > 0 {
                (done as f64 / total_bytes as f64 * 100.0).min(100.0)
            } else {
                0.0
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
                        edbg!("sender: DataTicketBatch tickets={}", b.tickets.len());
                        match validate_ticket_batch(&b, inner.cfg.allow_loopback_join) {
                            Ok(info) => {
                                tickets = Some(info);
                                spawn_workers = !workers_spawned;
                            }
                            Err((code, msg)) => {
                                edbg!("sender: ticket batch invalid: {msg}");
                                finalize(inner, token, "failed", failed_result(code, &msg, &manifest));
                                return;
                            }
                        }
                    }
                    msg::envelope::Body::ResumeGrant(_) => {
                        // MVP: resume is advertised but not exercised; ignore.
                    }
                    msg::envelope::Body::PartAck(pa) => {
                        edbg!(
                            "sender: PartAck file={} part={} status={}",
                            pa.file_index, pa.part_index, pa.status
                        );
                        ctx.on_part_ack(pa.file_index, pa.part_index, pa.status as u8);
                    }
                    msg::envelope::Body::FileVerified(fv) => match fv.status {
                        1 => {
                            verified_count = verified_count.saturating_add(1);
                            edbg!("sender: FileVerified ok file={} count={}/{}", fv.file_index, verified_count, total_files);
                        }
                        2 => {
                            finalize(inner, token, "failed", failed_result(2005, reason_message(2005), &manifest));
                            return;
                        }
                        3 => {
                            finalize(inner, token, "failed", failed_result(2006, reason_message(2006), &manifest));
                            return;
                        }
                        4 => {
                            finalize(inner, token, "failed", failed_result(2015, reason_message(2015), &manifest));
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
                        finalize(inner, token, "failed", failed_result(e.code, reason_message(e.code), &manifest));
                        return;
                    }
                    msg::envelope::Body::GoAway(g) => {
                        if g.code == 1001 {
                            finalize(inner, token, "cancelled", cancelled_result(&manifest));
                        } else {
                            finalize(inner, token, "failed", failed_result(2014, "The connection was closed.", &manifest));
                        }
                        return;
                    }
                    msg::envelope::Body::SessionComplete(sc) => match sc.result {
                        RES_OK => {
                            finalize(inner, token, "completed", completed_result(&manifest, sc.bytes_delivered.max(total_bytes)));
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
                            finalize(inner, token, "failed", failed_result(reason, reason_message(reason), &manifest));
                            return;
                        }
                    },
                    msg::envelope::Body::Ping(p) => {
                        let _ = ctrl.send_now(msg::envelope::Body::Pong(msg::Pong { nonce: p.nonce }));
                    }
                    msg::envelope::Body::Pong(_) => {}
                    other => {
                        let _ = ctrl.send_now(msg::envelope::Body::GoAway(msg::GoAway { code: 1002 }));
                        finalize(inner, token, "failed", failed_result(2009, &format!("unexpected message: {other:?}"), &manifest));
                        return;
                    }
                }
                if spawn_workers {
                    if let Some(t) = tickets.take() {
                        workers_spawned = true;
                        spawn_sender_workers(inner, &ctx, session_id, exporter_d, &t);
                        set_phase(inner, token, "transferring");
                    }
                }
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(5)),
            Err(e) => {
                edbg!("sender: control tick error: {e}");
                // Control lost. If every file was verified, treat as success.
                if total_files == 0 || verified_count >= total_files {
                    finalize(inner, token, "completed", completed_result(&manifest, total_bytes));
                } else {
                    finalize(inner, token, "failed", failed_result(2014, "The connection was lost.", &manifest));
                }
                return;
            }
        }
    }
}

fn spawn_sender_workers(
    inner: &EngineInner,
    ctx: &Arc<SenderCtx>,
    session_id: [u8; 16],
    exporter_d: [u8; 32],
    batch: &TicketBatchInfo,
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
            let cat = storage::Category::from_u32(f.declared_category).unwrap_or(storage::Category::Other);
            SavedFileView {
                name: workers::file_name(&f.relative_path).to_string(),
                relative_path: f.relative_path.clone(),
                category: cat.key().to_string(),
                category_dir: cat.dir_name().to_string(),
                size: f.size,
                final_path: String::new(),
                mime: f.declared_mime.clone(),
                blocked: false,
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
    let SessionInfo {
        tls,
        seq_tx,
        seq_rx,
        session_id,
        ..
    } = info;
    edbg!("receiver: session start seq_tx={seq_tx} seq_rx={seq_rx}");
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
            finalize(inner, token, "failed", receiver_failed(2014, &e.to_string(), &[]));
            return;
        }
    };
    edbg!("receiver: exporter_d ok, entering loop");

    let download_root = inner.cfg.download_root.clone();
    // Staging root for pending parts. Created only at Accept (doc 08 §7.1:
    // nothing is written to disk before the receiver accepts).
    let pending_dir = download_root.join(".liora-pending").join(hex_encode(&session_id));

    let mut saved: Vec<SavedFileView> = Vec::new();
    let mut recv_ctx: Option<Arc<ReceiverShared>> = None;
    let mut validated: Option<ValidatedManifest> = None;
    let mut assembler: Option<ManifestAssembler> = None;
    let mut review_ready = false;
    let mut accepted = false;
    let mut paused = false;
    let mut data_started = false;
    let mut last_progress = Instant::now();
    let mut last_done = 0u64;
    let mut last_speed_t = Instant::now();
    let mut bps = 0u64;

    loop {
        // Commands.
        let mut want_cancel = false;
        loop {
            let received = cmd_rx.try_recv();
            if let Ok(c) = &received {
                edbg!("receiver: cmd {c:?} (review_ready={review_ready} accepted={accepted})");
            }
            match received {
                Ok(SessionCmd::Accept) if review_ready && !accepted => {
                    edbg!("receiver: accept requested, building data context");
                    accepted = true;
                    review_ready = false;
                    let Some(v) = validated.as_ref() else { continue };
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
                        Ok(ctx) => {
                            // Protocol order (doc 06 §7.3): ManifestDecision →
                            // DataTicketBatch → ResumeGrant.
                            if let Err(e) = ctrl.send_now(msg::envelope::Body::ManifestDecision(
                                msg::ManifestDecision { accept: true },
                            )) {
                                edbg!("receiver: ManifestDecision send failed: {e}");
                                finalize(inner, token, "failed", receiver_failed(2014, &e, &saved));
                                cleanup_pending(&recv_ctx, &pending_dir);
                                return;
                            }
                            if let Err(e) = send_ticket_batch(&mut ctrl, &ctx) {
                                edbg!("receiver: send_ticket_batch failed: {e}");
                                finalize(inner, token, "failed", receiver_failed(2014, &e, &saved));
                                cleanup_pending(&recv_ctx, &pending_dir);
                                return;
                            }
                            recv_ctx = Some(ctx);
                            set_phase(inner, token, "preparing");
                            edbg!("receiver: decision + tickets sent, preparing");
                        }
                        Err(e) => {
                            edbg!("receiver: build_receiver_context failed: {e}");
                            finalize(inner, token, "failed", receiver_failed(2002, &e, &saved));
                            return;
                        }
                    }
                }
                Ok(SessionCmd::Decline) if review_ready => {
                    let _ = ctrl.send_now(msg::envelope::Body::ManifestDecision(msg::ManifestDecision {
                        accept: false,
                    }));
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
                    if matches!(current_phase(inner, token).as_str(), "transferring" | "preparing") =>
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
            let _ = ctrl.send_now(msg::envelope::Body::ControlCommand(control_command(CMD_CANCEL)));
            let _ = ctrl.send_now(msg::envelope::Body::SessionComplete(session_complete(
                RES_CANCELLED,
                2011,
                saved.len() as u64,
                saved_bytes(&saved),
            )));
            finalize(inner, token, "cancelled", receiver_cancelled(&saved));
            return;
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
                finalize(inner, token, "failed", receiver_failed(2015, reason_message(2015), &saved));
                return;
            }
            if let Some(fatal) = r.fatal.lock().unwrap().take() {
                edbg!(
                    "receiver: data worker fatal code={} goaway={} file={:?} status={:?}",
                    fatal.code, fatal.goaway, fatal.file_index, fatal.status
                );
                handle_receiver_fatal(&mut ctrl, &fatal);
                cleanup_pending(&recv_ctx, &pending_dir);
                finalize(inner, token, "failed", receiver_failed(fatal.code, reason_message(fatal.code), &saved));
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
                let files_total = validated.as_ref().map(|v| v.files().count() as u32).unwrap_or(0);
                let now = Instant::now();
                let dt = now.duration_since(last_speed_t).as_secs_f64();
                if dt > 0.0 {
                    bps = ((vb.saturating_sub(last_done)) as f64 / dt) as u64;
                    last_done = vb;
                    last_speed_t = now;
                }
                let percent = if total > 0 {
                    (vb as f64 / total as f64 * 100.0).min(100.0)
                } else {
                    0.0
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
                    },
                );
            }
        }

        // Control tick.
        match ctrl.tick(true) {
            Ok(Some(inc)) => {
                match inc.body {
                    msg::envelope::Body::ManifestBegin(b) => {
                        edbg!("receiver: ManifestBegin entries={} bytes={}", b.total_entries, b.total_bytes);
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
                                finalize(inner, token, "failed", receiver_failed(2000, reason_message(2000), &saved));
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
                            finalize(inner, token, "failed", receiver_failed(code, reason_message(code), &saved));
                            return;
                        }
                        if a.is_complete() {
                            let a = assembler.take().unwrap();
                            match a.finish() {
                                Ok(v) => {
                                    edbg!("receiver: manifest complete, files={} dirs={}", v.files().count(), v.dirs().count());
                                    let view = build_manifest_view(&v, &download_root);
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
                                    finalize(inner, token, "failed", receiver_failed(code, reason_message(code), &saved));
                                    return;
                                }
                            }
                        }
                    }
                    msg::envelope::Body::FileComplete(fc) => {
                        edbg!(
                            "receiver: FileComplete file={} parts={} size={}",
                            fc.file_index, fc.part_count, fc.size
                        );
                        let Some(r) = recv_ctx.clone() else {
                            cleanup_pending(&recv_ctx, &pending_dir);
                            finalize(inner, token, "failed", receiver_failed(2009, reason_message(2009), &saved));
                            return;
                        };
                        let mut outcome = handle_file_complete(&r, &fc, &download_root);
                        if matches!(outcome, FileOutcome::Pending) {
                            std::thread::sleep(Duration::from_millis(50));
                            outcome = handle_file_complete(&r, &fc, &download_root);
                        }
                        edbg!("receiver: FileComplete file={} outcome={:?}", fc.file_index, std::mem::discriminant(&outcome));
                        match outcome {
                            FileOutcome::Published(view) => {
                                saved.push(view);
                                let _ = ctrl.send_now(msg::envelope::Body::FileVerified(msg::FileVerified {
                                    file_index: fc.file_index,
                                    status: 1,
                                }));
                            }
                            FileOutcome::Pending => {
                                cleanup_pending(&recv_ctx, &pending_dir);
                                finalize(inner, token, "failed", receiver_failed(2005, reason_message(2005), &saved));
                                return;
                            }
                            FileOutcome::Integrity => {
                                let _ = ctrl.send_now(msg::envelope::Body::FileVerified(msg::FileVerified {
                                    file_index: fc.file_index,
                                    status: 2,
                                }));
                                cleanup_pending(&recv_ctx, &pending_dir);
                                finalize(inner, token, "failed", receiver_failed(2005, reason_message(2005), &saved));
                                return;
                            }
                            FileOutcome::Storage => {
                                let _ = ctrl.send_now(msg::envelope::Body::FileVerified(msg::FileVerified {
                                    file_index: fc.file_index,
                                    status: 3,
                                }));
                                cleanup_pending(&recv_ctx, &pending_dir);
                                finalize(inner, token, "failed", receiver_failed(2006, reason_message(2006), &saved));
                                return;
                            }
                            FileOutcome::Danger => {
                                let _ = ctrl.send_now(msg::envelope::Body::FileVerified(msg::FileVerified {
                                    file_index: fc.file_index,
                                    status: 4,
                                }));
                                cleanup_pending(&recv_ctx, &pending_dir);
                                finalize(inner, token, "failed", receiver_failed(2015, reason_message(2015), &saved));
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
                            let _ = ctrl.send_now(msg::envelope::Body::SessionComplete(session_complete(
                                RES_CANCELLED,
                                2011,
                                saved.len() as u64,
                                saved_bytes(&saved),
                            )));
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
                        finalize(inner, token, "failed", receiver_failed(e.code, reason_message(e.code), &saved));
                        return;
                    }
                    msg::envelope::Body::GoAway(g) => {
                        cleanup_pending(&recv_ctx, &pending_dir);
                        if g.code == 1001 {
                            finalize(inner, token, "cancelled", receiver_cancelled(&saved));
                        } else {
                            finalize(inner, token, "failed", receiver_failed(2014, "The connection was closed.", &saved));
                        }
                        return;
                    }
                    msg::envelope::Body::SessionComplete(sc) => {
                        edbg!("receiver: SessionComplete result={} reason={}", sc.result, sc.reason);
                        match sc.result {
                        RES_OK => {
                            let files_total = saved.len() as u64;
                            let bytes = saved_bytes(&saved);
                            let _ = ctrl.send_now(msg::envelope::Body::SessionComplete(session_complete(
                                RES_OK,
                                0,
                                files_total,
                                bytes,
                            )));
                            create_empty_dirs(validated.as_ref(), &download_root);
                            // Stop the data plane and remove the (now empty)
                            // staging dir; published files are untouched.
                            cleanup_pending(&recv_ctx, &pending_dir);
                            finalize(inner, token, "completed", receiver_completed(&saved, files_total, bytes));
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
                            finalize(inner, token, "failed", receiver_failed(reason, reason_message(reason), &saved));
                            return;
                        }
                        }
                    }
                    msg::envelope::Body::Ping(p) => {
                        let _ = ctrl.send_now(msg::envelope::Body::Pong(msg::Pong { nonce: p.nonce }));
                    }
                    msg::envelope::Body::Pong(_) => {}
                    other => {
                        let _ = ctrl.send_now(msg::envelope::Body::GoAway(msg::GoAway { code: 1002 }));
                        cleanup_pending(&recv_ctx, &pending_dir);
                        finalize(inner, token, "failed", receiver_failed(2009, &format!("unexpected message: {other:?}"), &saved));
                        return;
                    }
                }
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(5)),
            Err(e) => {
                edbg!("receiver: control tick error: {e}");
                cleanup_pending(&recv_ctx, &pending_dir);
                finalize(inner, token, "failed", receiver_failed(2014, "The connection was lost.", &saved));
                return;
            }
        }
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
) -> Result<Arc<ReceiverShared>, String> {
    let listener = TcpListener::bind(("0.0.0.0", 0)).map_err(|e| e.to_string())?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    let cert: TlsCert = tls::generate_ephemeral_cert().map_err(|e| e.to_string())?;
    let pin = cert.spki_sha256;
    let server_cfg = tls::server_config(&cert, liora_crypto::ALPN_DATA).map_err(|e| e.to_string())?;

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
        let mut tid = [0u8; 16];
        loop {
            tid = liora_crypto::rng::bytes::<16>().map_err(|e| e.to_string())?;
            if seen.insert(tid) {
                break;
            }
        }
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
    Ok(ctx)
}

fn send_ticket_batch(ctrl: &mut CtrlConn, ctx: &ReceiverShared) -> Result<(), String> {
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
        epoch: 0,
        tickets: ticket_msgs,
        data_addresses: ctx.data_addresses.iter().map(|a| a.to_vec()).collect(),
        data_port: ctx.data_port as u32,
        data_cert_spki_sha256: ctx.data_cert_pin.to_vec(),
    };
    ctrl.send_now(msg::envelope::Body::DataTickets(batch))?;
    let token_id = liora_crypto::rng::bytes::<16>().map_err(|e| e.to_string())?;
    let secret = liora_crypto::rng::bytes::<32>().map_err(|e| e.to_string())?;
    ctrl.send_now(msg::envelope::Body::ResumeGrant(msg::ResumeGrant {
        token_id: token_id.to_vec(),
        secret: secret.to_vec(),
        next_epoch: 1,
        grace_remaining_ms: 0,
    }))?;
    Ok(())
}

fn handle_file_complete(
    ctx: &ReceiverShared,
    fc: &msg::FileComplete,
    download_root: &Path,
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
        });
    }
    {
        let parts = file.parts.lock().unwrap();
        edbg!(
            "handle_file_complete file={} verified_count={} part_count={}",
            fc.file_index, parts.verified_count, entry.part_count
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
    publish_file(&file, &cls, download_root)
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
    let dest = storage::destination_for(download_root, cls.category, &entry.relative_path)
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

fn create_empty_dirs(validated: Option<&ValidatedManifest>, download_root: &Path) {
    let Some(v) = validated else { return };
    for entry in v.dirs() {
        let Ok(rel) = storage::sanitize_relative_path(&entry.relative_path) else {
            continue;
        };
        let dest = download_root
            .join(storage::Category::Other.dir_name())
            .join(rel);
        let _ = std::fs::create_dir_all(dest);
    }
}

fn build_manifest_view(v: &ValidatedManifest, download_root: &Path) -> ManifestView {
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
    ManifestView {
        total_files: v.files().count() as u32,
        total_dirs: v.dirs().count() as u32,
        total_bytes: v.total_bytes(),
        entries,
        dangerous,
        danger_reasons,
        categories: category_counts,
        destination_hint: format!(
            "Files are sorted into category folders under {}",
            download_root.display()
        ),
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
        let base = std::env::temp_dir().join(format!(
            "liora-engine-test-{}-{}",
            tag,
            std::process::id()
        ));
        EngineConfig {
            data_dir: base.join("data"),
            download_root: base.join("downloads"),
            alias: Some("Test Device".into()),
            discovery,
            listen_port: 0,
            allow_loopback_join: false,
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
}