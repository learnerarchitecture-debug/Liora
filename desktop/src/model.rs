//! Local, tolerant view of the `liora-core` snapshot JSON contract.
//!
//! The engine's public JSON shape is frozen (shared with FFI/Android). We
//! deserialize into local structs with `#[serde(default)]` so a missing or
//! renamed optional field can never crash the UI; unknown fields are ignored.

use serde::Deserialize;

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Snapshot {
    pub phase: String,
    pub local_alias: String,
    pub local_role: String,
    pub peer_alias: Option<String>,
    /// Short fingerprint of the peer's hybrid identity for out-of-band
    /// verification (`None` before a peer identity is established).
    pub peer_fingerprint: Option<String>,
    pub phrase: Option<String>,
    pub mode: Option<String>,
    pub session_id_short: Option<String>,
    pub download_root: String,
    pub offer_locked: bool,
    pub discoverable: bool,
    pub error: Option<String>,
    pub offer: Option<Offer>,
    pub manifest: Option<Manifest>,
    pub progress: Option<Progress>,
    pub result: Option<TransferResult>,
    pub peers: Vec<Peer>,
    pub radar: Radar,
    pub outgoing: Vec<OutgoingFile>,
    pub outgoing_bytes: u64,
    /// Locally trusted devices.
    pub trusted_devices: Vec<TrustedDevice>,
    /// True when non-trusted offers/joins are blocked.
    pub trusted_only: bool,
    /// Trust-store integrity warning (empty store, fail-closed).
    pub trust_warning: Option<String>,
    /// Armed trusted-receive state.
    pub trusted_receive: TrustedReceive,
    /// The persisted "always receive from trusted devices" mode (independent of
    /// whether the listener is currently armed).
    #[serde(default)]
    pub trusted_receive_always: bool,
    /// True while the active session is attempting to resume.
    pub reconnecting: bool,
    /// Milliseconds until the resume grace deadline (when reconnecting).
    pub reconnect_deadline_ms: u64,
    /// True after a successful resume until the next state change.
    pub reconnect_restored: bool,
    /// Storage layout (`categories` or `single_folder`).
    pub storage_layout: String,
    /// Sender bandwidth cap in bytes/sec (0 = unlimited).
    pub bandwidth_limit_bps: u64,
    /// True when the last QR/CODE session peer can be trusted (opt-in).
    pub can_trust_peer: bool,
    /// Security Center summary.
    pub security: Security,
}

impl Snapshot {
    pub fn phase(&self) -> &str {
        if self.phase.is_empty() {
            "idle"
        } else {
            self.phase.as_str()
        }
    }

    pub fn is_offer(&self) -> bool {
        self.phase() == "offer"
    }

    /// Phases where a pairing/transfer session is in flight.
    pub fn is_active_session(&self) -> bool {
        matches!(
            self.phase(),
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

    /// True when a trusted device can be reconnected to right now.
    pub fn has_trusted_devices(&self) -> bool {
        !self.trusted_devices.is_empty()
    }

    pub fn is_terminal(&self) -> bool {
        matches!(
            self.phase(),
            "completed" | "declined" | "cancelled" | "failed"
        )
    }

    /// True when the content area should be owned by the session flow.
    pub fn has_session_view(&self) -> bool {
        self.is_offer() || self.is_active_session() || (self.is_terminal() && self.result.is_some())
    }

    pub fn local_role_label(&self) -> &str {
        match self.local_role.as_str() {
            "sender" => "Sender",
            "receiver" => "Receiver",
            _ => "Idle",
        }
    }
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Offer {
    pub uri: String,
    pub code: String,
    pub expires_in_ms: u64,
    pub role: String,
    pub port: u16,
    pub hosts: Vec<String>,
    pub locked: bool,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Manifest {
    pub total_files: u32,
    pub total_dirs: u32,
    pub total_bytes: u64,
    pub entries: Vec<ManifestEntry>,
    pub dangerous: bool,
    pub danger_reasons: Vec<String>,
    pub categories: Vec<CategoryCount>,
    pub destination_hint: String,
    /// Free bytes on the destination filesystem at review time (`None` when
    /// the engine could not determine it — the preflight then shows no warning).
    pub free_bytes: Option<u64>,
    /// True when the destination is known to lack space for `total_bytes`.
    pub insufficient_space: bool,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct ManifestEntry {
    pub index: u32,
    pub relative_path: String,
    pub is_dir: bool,
    pub size: u64,
    pub category: String,
    pub mime: String,
    pub dangerous: bool,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct CategoryCount {
    pub category: String,
    pub category_dir: String,
    pub files: u32,
    pub bytes: u64,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Progress {
    pub total_bytes: u64,
    pub done_bytes: u64,
    pub files_total: u32,
    pub files_done: u32,
    pub bytes_per_sec: u64,
    pub current_file: String,
    pub percent: f64,
    /// Milliseconds since the transfer session began.
    pub elapsed_ms: u64,
    /// Estimated milliseconds until completion; `0` when not yet estimable.
    pub eta_ms: u64,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct TransferResult {
    pub kind: String,
    pub title: String,
    pub message: String,
    pub reason: Option<u32>,
    pub files: Vec<SavedFile>,
    pub files_delivered: u64,
    pub bytes_delivered: u64,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct SavedFile {
    pub name: String,
    pub relative_path: String,
    pub category: String,
    pub category_dir: String,
    pub size: u64,
    pub final_path: String,
    pub mime: String,
    pub blocked: bool,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Peer {
    pub id: String,
    pub name: String,
    pub role: String,
    pub offer: bool,
    pub can_pair: bool,
    pub caps: u32,
    pub port: u16,
    pub addresses: Vec<String>,
    pub age_secs: u64,
    /// True when this peer is advertising armed trusted receive.
    pub can_trusted_receive: bool,
}

/// One trusted device (local mirror of the engine view).
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct TrustedDevice {
    pub id: String,
    pub alias: String,
    pub phrase: String,
    pub fingerprint: String,
    pub paired_at_ms: u64,
    pub last_seen_ms: u64,
    pub protocol_version: u32,
    /// Opt-in: accept this device's files without the per-transfer Approve tap.
    #[serde(default)]
    pub auto_accept: bool,
}

/// Armed trusted-receive window state.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct TrustedReceive {
    pub armed: bool,
    pub expires_in_ms: u64,
    pub port: u16,
    /// True when armed in "always receive" mode (no expiry; auto re-arms while
    /// foregrounded). Manifest approval still applies.
    pub persistent: bool,
}

/// One in-memory security activity entry.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct SecurityActivity {
    pub at_ms: u64,
    pub kind: String,
    pub detail: String,
}

/// Security Center summary (local mirror).
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Security {
    pub protocol_version: u32,
    pub suite: String,
    pub trusted_count: u32,
    pub trusted_only: bool,
    pub trust_warning: Option<String>,
    pub identity_fingerprint: String,
    pub storage_layout: String,
    pub download_root: String,
    pub in_memory_only: bool,
    pub activity: Vec<SecurityActivity>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Radar {
    pub scanning: bool,
    pub iface: String,
    pub cidr: String,
    pub total: usize,
    pub probed: usize,
    pub hosts: Vec<RadarHost>,
    pub error: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct RadarHost {
    pub ip: String,
    pub open_ports: Vec<u16>,
    pub hints: Vec<String>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct OutgoingFile {
    pub name: String,
    pub size: u64,
}
