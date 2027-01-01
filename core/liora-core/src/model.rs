//! Serializable view models shared with the FFI and UI layers.

use serde::{Deserialize, Serialize};

/// A file published by the receiver.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct SavedFileView {
    /// Display name (last path component, sanitized).
    pub name: String,
    /// Relative path inside the transfer.
    pub relative_path: String,
    /// Category key (`images`, `videos`, ...).
    pub category: String,
    /// Category folder name (`Images`, `Videos`, ...).
    pub category_dir: String,
    /// File size in bytes.
    pub size: u64,
    /// Final path on the receiver (inside the configured download root).
    pub final_path: String,
    /// Detected MIME type.
    pub mime: String,
    /// True when blocked by the arrival-time dangerous-content gate.
    pub blocked: bool,
    /// True when the `as_shared` layout published this file: the receiver's
    /// public import should keep the sender's folder structure (no category
    /// folder). Defaults to false for the category layouts.
    #[serde(default)]
    pub as_shared: bool,
}

/// One manifest entry shown at review time.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ManifestEntryView {
    /// Manifest index.
    pub index: u32,
    /// Relative path.
    pub relative_path: String,
    /// True for directories.
    pub is_dir: bool,
    /// File size in bytes (0 for directories).
    pub size: u64,
    /// Extension-based category key.
    pub category: String,
    /// Advisory MIME type.
    pub mime: String,
    /// True when the entry looks dangerous by extension or sender hints.
    pub dangerous: bool,
}

/// Category summary chip.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct CategoryCount {
    /// Category key.
    pub category: String,
    /// Human folder name.
    pub category_dir: String,
    /// Number of files.
    pub files: u32,
    /// Bytes in that category.
    pub bytes: u64,
}

/// Manifest preview for the consent screen.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ManifestView {
    /// Number of files.
    pub total_files: u32,
    /// Number of directories.
    pub total_dirs: u32,
    /// Total payload bytes.
    pub total_bytes: u64,
    /// Entries (capped for JSON size; the complete list is validated in core).
    pub entries: Vec<ManifestEntryView>,
    /// True when at least one entry carries danger flags.
    pub dangerous: bool,
    /// Short reason labels for the danger card (e.g. extension names).
    pub danger_reasons: Vec<String>,
    /// Per-category counts.
    pub categories: Vec<CategoryCount>,
    /// Destination hint text.
    pub destination_hint: String,
    /// Free bytes on the destination filesystem at review time. `None` means it
    /// could not be determined, in which case the preflight is skipped (never
    /// treated as "no space").
    #[serde(default)]
    pub free_bytes: Option<u64>,
    /// True when the destination is known to lack space for `total_bytes`. The
    /// receiver refuses to accept the manifest in this case until space frees up.
    #[serde(default)]
    pub insufficient_space: bool,
}

/// Outgoing file summary for the sender's selection screen.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct OutgoingFileView {
    /// Display file name.
    pub name: String,
    /// Size in bytes.
    pub size: u64,
}

/// A live pairing offer.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct OfferView {
    /// QR pairing URI.
    pub uri: String,
    /// Display code as `XXXX-XXXX`.
    pub code: String,
    /// Milliseconds until expiry.
    pub expires_in_ms: u64,
    /// Host role: `receiver` or `sender`.
    pub role: String,
    /// TCP port of the control listener.
    pub port: u16,
    /// Advertised LAN hosts.
    pub hosts: Vec<String>,
    /// True after five failed confirmation attempts until a new offer is made.
    pub locked: bool,
}

/// Progress view for the active or just-finished session.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ProgressView {
    /// Total bytes to transfer.
    pub total_bytes: u64,
    /// Bytes already verified/acknowledged.
    pub done_bytes: u64,
    /// Total files.
    pub files_total: u32,
    /// Files fully verified/published.
    pub files_done: u32,
    /// Smoothed bytes per second.
    pub bytes_per_sec: u64,
    /// Current file name.
    pub current_file: String,
    /// Percent complete (0-100).
    pub percent: f64,
    /// Milliseconds since the transfer session began.
    #[serde(default)]
    pub elapsed_ms: u64,
    /// Estimated milliseconds until completion; `0` when not yet estimable
    /// (speed unknown or nothing left to send).
    #[serde(default)]
    pub eta_ms: u64,
}

/// Terminal outcome shown on the completion/failure screen.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ResultView {
    /// `completed` | `declined` | `cancelled` | `failed`.
    pub kind: String,
    /// Short headline.
    pub title: String,
    /// Body copy.
    pub message: String,
    /// Post-auth reason code, when any.
    pub reason: Option<u32>,
    /// Files received/published (receiver).
    pub files: Vec<SavedFileView>,
    /// Files delivered/verified.
    pub files_delivered: u64,
    /// Bytes delivered/verified.
    pub bytes_delivered: u64,
}

/// A discovered Liora peer.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct PeerView {
    /// Rotating discovery ID.
    pub id: String,
    /// Sanitized alias.
    pub name: String,
    /// `available` | `pairing` | `sending` | `receiving`.
    pub role: String,
    /// Open offer flag.
    pub offer: bool,
    /// True when this peer is advertising an open pairing offer.
    pub can_pair: bool,
    /// Capability mask.
    pub caps: u32,
    /// Control port.
    pub port: u16,
    /// Candidate IPv4 addresses (strings).
    pub addresses: Vec<String>,
    /// Seconds since last response.
    pub age_secs: u64,
    /// True when this peer is advertising armed trusted receive
    /// (`role=receiving`, `offer=0`, `CAP_TRUSTED_RECONNECT`).
    pub can_trusted_receive: bool,
}

/// One trusted device shown in the Trusted screen and Security Center.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct TrustedDeviceView {
    /// Stable entry id (hex bundle hash).
    pub id: String,
    /// User-chosen/suggested display alias.
    pub alias: String,
    /// Verification phrase captured at pairing time.
    pub phrase: String,
    /// Short fingerprint of the hybrid public identity.
    pub fingerprint: String,
    /// First-trusted date (Unix ms).
    pub paired_at_ms: u64,
    /// Last successful trusted use (Unix ms).
    pub last_seen_ms: u64,
    /// Last-known protocol version.
    pub protocol_version: u32,
    /// When true, files from this trusted device are accepted automatically
    /// (no per-transfer Approve tap). Opt-in per device; default false, so the
    /// normal "review and accept" gate is unchanged unless the user opts in.
    #[serde(default)]
    pub auto_accept: bool,
}

/// Armed trusted-receive window state.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct TrustedReceiveView {
    /// True while this device accepts TRUSTED reconnects from stored entries.
    pub armed: bool,
    /// Milliseconds remaining in the arming window (0 when `persistent`).
    pub expires_in_ms: u64,
    /// Control listener port while armed.
    pub port: u16,
    /// True when armed in "always receive" mode (no expiry; re-arms itself
    /// while the app is in the foreground). Manifest approval still applies.
    pub persistent: bool,
}

/// One in-memory session security activity entry (never persisted).
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct SecurityActivityView {
    /// Unix milliseconds when the event occurred.
    pub at_ms: u64,
    /// Short event kind (`pairing`, `transfer`, `trust`, `session`, ...).
    pub kind: String,
    /// Generic, user-safe description (no file names or paths).
    pub detail: String,
}

/// Security Center summary.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct SecurityView {
    /// Protocol version label (`liora/1`).
    pub protocol_version: u32,
    /// Cryptographic profile summary.
    pub suite: String,
    /// Number of locally trusted devices.
    pub trusted_count: u32,
    /// True when trusted-only mode is active.
    pub trusted_only: bool,
    /// Trust-store integrity warning, when the store was reset.
    pub trust_warning: Option<String>,
    /// Short fingerprint of this device's hybrid public identity.
    pub identity_fingerprint: String,
    /// Storage layout (`categories` or `single_folder`).
    pub storage_layout: String,
    /// Effective receiver root.
    pub download_root: String,
    /// True when session keys/tickets/grants/activity live only in memory.
    pub in_memory_only: bool,
    /// Recent in-memory session activity (newest first, capped).
    pub activity: Vec<SecurityActivityView>,
}

/// One LAN Radar host.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct RadarHostView {
    /// IPv4 address.
    pub ip: String,
    /// Open probe ports.
    pub open_ports: Vec<u16>,
    /// Hint labels.
    pub hints: Vec<String>,
}

/// Radar state view.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct RadarView {
    /// True while a scan runs.
    pub scanning: bool,
    /// Interface name.
    pub iface: String,
    /// CIDR label.
    pub cidr: String,
    /// Candidate count.
    pub total: usize,
    /// Probed count.
    pub probed: usize,
    /// Reachable hosts.
    pub hosts: Vec<RadarHostView>,
    /// Optional diagnostic message.
    pub error: Option<String>,
}

/// Complete engine snapshot polled by the UI.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Snapshot {
    /// Machine phase: `idle`, `offer`, `connecting`, `awaiting_manifest`,
    /// `manifest_review`, `waiting_accept`, `preparing`, `transferring`,
    /// `paused`, `reconnecting`, `completed`, `declined`, `cancelled`,
    /// `failed`.
    pub phase: String,
    /// Local device alias.
    pub local_alias: String,
    /// Local role in the current offer/session (`sender`/`receiver`/empty).
    pub local_role: String,
    /// Peer alias when known.
    pub peer_alias: Option<String>,
    /// Short fingerprint of the peer's hybrid public identity, shown so a user
    /// can confirm out-of-band that they are paired with the expected device.
    /// `None` before a peer identity is established.
    #[serde(default)]
    pub peer_fingerprint: Option<String>,
    /// Verification phrase.
    pub phrase: Option<String>,
    /// Pairing mode (`qr`/`code`).
    pub mode: Option<String>,
    /// Open offer, if any.
    pub offer: Option<OfferView>,
    /// Manifest review view, when received.
    pub manifest: Option<ManifestView>,
    /// Live progress, when a session exists.
    pub progress: Option<ProgressView>,
    /// Terminal result after completion/decline/cancel/failure.
    pub result: Option<ResultView>,
    /// Generic error message.
    pub error: Option<String>,
    /// Discovered peers.
    pub peers: Vec<PeerView>,
    /// Radar state.
    pub radar: RadarView,
    /// Short session id (first 8 hex chars).
    pub session_id_short: Option<String>,
    /// Download root directory (receiver destination base).
    pub download_root: String,
    /// True when the active pairing offer has been locked after five failures.
    pub offer_locked: bool,
    /// Whether this device is currently advertising discoverability.
    pub discoverable: bool,
    /// Files chosen for the next outgoing transfer.
    pub outgoing: Vec<OutgoingFileView>,
    /// Total bytes of outgoing files.
    pub outgoing_bytes: u64,
    /// Locally trusted devices.
    pub trusted_devices: Vec<TrustedDeviceView>,
    /// True when non-trusted offers/joins are blocked.
    pub trusted_only: bool,
    /// Trust-store integrity warning (empty store, fail-closed).
    pub trust_warning: Option<String>,
    /// Armed trusted-receive state.
    pub trusted_receive: TrustedReceiveView,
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
    /// Sender bandwidth cap in bytes per second. `0` means unlimited (default).
    /// Persisted in `settings.json` and applied live to the active transfer.
    #[serde(default)]
    pub bandwidth_limit_bps: u64,
    /// True when the last QR/CODE session peer can be trusted (opt-in).
    pub can_trust_peer: bool,
    /// Security Center summary.
    pub security: SecurityView,
}
