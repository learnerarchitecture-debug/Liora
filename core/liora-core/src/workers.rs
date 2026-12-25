//! Data-channel engines: sender stream workers and receiver listeners.
//!
//! Wire rules: doc 06 Â§4.2 (frames), Â§7.4 (DataAuth), Â§8 (parts, PartAck,
//! FileComplete, FileVerified, danger gate).

use std::collections::{HashMap, HashSet};
use std::fs::{File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::net::{Ipv4Addr, Shutdown, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, mpsc};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use liora_crypto::tls;
use liora_crypto::{ALPN_CTRL, ALPN_DATA, EXPORTER_CONTEXT_RESUME_PREFIX, EXPORTER_LABEL_BIND};
use liora_proto::framing::{
    self, DATA_AUTH_FRAME_TYPE, DATA_AUTH_OK_FRAME_TYPE, DATA_ERROR_FRAME_TYPE, DataFrame,
    DataHeader, PART_SIZE,
};
use liora_proto::msg;
use liora_storage::Classification;
use liora_transfer::SourceManifest;
use prost::Message as ProstMessage;
use zeroize::Zeroize;

use crate::tlsconn::{TlsConn, ct_eq, hmac_sha256};

/// Debug trace, enabled with the `LIORA_DEBUG` environment variable.
macro_rules! wdbg {
    ($($arg:tt)*) => {
        if std::env::var_os("LIORA_DEBUG").is_some() {
            eprintln!("[liora-worker] {}", format!($($arg)*));
        }
    };
}

/// Expected payload length of `part_index` in a file of `size` bytes.
pub(crate) fn expected_part_len(size: u64, part_count: u64, part_index: u64) -> u64 {
    if part_count == 0 || part_index >= part_count {
        return 0;
    }
    if part_index + 1 < part_count {
        u64::from(PART_SIZE)
    } else {
        size.saturating_sub(part_index.saturating_mul(u64::from(PART_SIZE)))
    }
}

/// Extract the display name (last path component).
pub(crate) fn file_name(rel: &str) -> &str {
    rel.rsplit(['/', '\\']).next().unwrap_or(rel)
}

/// Arrival-time dangerous-content gate test.
///
/// `disclosed_flags` is the receiver extension flags unioned with the sender's
/// `declared_flags` shown at Accept; unknown declared bits count as disclosed
/// danger conservatively. Returns true when the content gate must block.
pub(crate) fn must_block_undisclosed(
    ext_flags: u32,
    declared_flags: u32,
    content_flags: u32,
) -> bool {
    let disclosed = ext_flags | declared_flags;
    let disclosed_danger = liora_storage::is_dangerous(disclosed)
        || (declared_flags & !liora_storage::FLAG_DANGEROUS_MASK) != 0;
    !disclosed_danger && liora_storage::is_dangerous(content_flags)
}

fn data_auth_mac(
    secret: &[u8; 32],
    label: &[u8],
    exporter_d: &[u8; 32],
    session_id: &[u8; 16],
    ticket_id: &[u8; 16],
    stream_id: u32,
) -> [u8; 32] {
    let sid = stream_id.to_be_bytes();
    hmac_sha256(
        secret,
        &[
            label,
            exporter_d.as_slice(),
            session_id.as_slice(),
            ticket_id.as_slice(),
            sid.as_slice(),
        ],
    )
}

fn write_auth_frame(conn: &mut TlsConn, frame_type: u8, body: &[u8]) -> Result<(), String> {
    let frame = framing::encode_auth_frame(frame_type, body).map_err(|e| e.to_string())?;
    conn.write_all(&frame).map_err(|e| e.to_string())?;
    conn.flush().map_err(|e| e.to_string())?;
    Ok(())
}

fn send_data_error(conn: &mut TlsConn, code: u32) {
    let err = msg::Error {
        code,
        detail: String::new(),
    };
    let _ = write_auth_frame(conn, DATA_ERROR_FRAME_TYPE, &err.encode_to_vec());
}

// ---------------------------------------------------------------------------
// Sender
// ---------------------------------------------------------------------------

/// One part to dispatch, flattened in global `(file_index, part_index)` order.
#[derive(Clone, Debug)]
pub(crate) struct PartJob {
    /// Ordinal into `SourceManifest.files`.
    pub file_ord: usize,
    /// Manifest entry index (kind == file) used on the wire as `file_index`.
    pub entry_index: u32,
    /// Part index inside the file.
    pub part_index: u64,
}

/// Per-file sender state guarded by `SenderCtx.shared`.
pub(crate) struct SenderFileShared {
    pub parts_acked: u64,
    pub part_hashes: Vec<Option<[u8; 32]>>,
    pub complete_sent: bool,
    pub verified: bool,
}

/// Shared mutable sender transfer state.
pub(crate) struct SenderShared {
    pub jobs: Vec<PartJob>,
    pub ack_status: Vec<Option<u8>>,
    pub acked: Vec<bool>,
    pub attempts: Vec<u8>,
    pub next_job: usize,
    pub files: Vec<SenderFileShared>,
    pub file_part_counts: Vec<u64>,
    /// Parts picked by a worker whose `PartAck` has not arrived yet.
    pub unacked: usize,
    /// Bytes acknowledged at least once (progress).
    pub done_bytes: u64,
    pub pause_requested: bool,
    pub paused: bool,
    pub cancelled: bool,
    pub fail_reason: Option<u32>,
    /// Bumped on every reconnect so workers from the old epoch/control
    /// connection exit quietly without flagging a session failure.
    pub generation: u64,
}

/// A token-bucket rate limiter that caps sender throughput.
///
/// `bytes_per_sec == 0` disables limiting (the default). Otherwise tokens
/// accrue at the configured rate up to a one-second burst cap, and
/// [`BandwidthLimiter::acquire`] blocks — in short slices so a changed limit
/// or an abort stays responsive — until `n` bytes of credit are available, then
/// consumes them. This paces part dispatch without altering the wire protocol.
pub(crate) struct BandwidthLimiter {
    bytes_per_sec: Arc<AtomicU64>,
    /// Set when the transfer is cancelled / failed / reconnecting so a long
    /// throttle sleep never outlives the session it belongs to.
    abort: Arc<AtomicBool>,
    /// `(available token bytes, instant of the last refill)`.
    state: Mutex<(f64, Instant)>,
}

impl BandwidthLimiter {
    pub fn new(bytes_per_sec: Arc<AtomicU64>, abort: Arc<AtomicBool>) -> Self {
        BandwidthLimiter {
            bytes_per_sec,
            abort,
            state: Mutex::new((0.0, Instant::now())),
        }
    }

    /// Block until `n` bytes may be sent. Returns immediately when unlimited or
    /// when `abort` is set (the caller re-checks session state afterwards).
    pub fn acquire(&self, n: usize) {
        let bps_u64 = self.bytes_per_sec.load(Ordering::Relaxed);
        if bps_u64 == 0 {
            return; // unlimited
        }
        let bps = bps_u64 as f64;
        let cap = bps; // one second of burst credit
        let need = n as f64;
        loop {
            if self.abort.load(Ordering::Relaxed) {
                return;
            }
            let slice = {
                let mut st = self.state.lock().unwrap();
                let (tokens, last) = &mut *st;
                let now = Instant::now();
                let elapsed = now.duration_since(*last).as_secs_f64().max(0.0);
                *tokens = (*tokens + elapsed * bps).min(cap);
                *last = now;
                if *tokens >= need {
                    *tokens -= need;
                    return; // fully charged: dispatch now
                }
                let deficit = need - *tokens;
                Duration::from_secs_f64(deficit / bps).min(Duration::from_millis(50))
            };
            thread::sleep(slice);
        }
    }
}

/// Sender transfer context shared by the session thread and data workers.
pub(crate) struct SenderCtx {
    pub manifest: SourceManifest,
    pub file_entry: Vec<u32>,
    pub job_index: HashMap<(u32, u64), usize>,
    pub shared: Mutex<SenderShared>,
    pub cond: Condvar,
    /// Live data sockets of the current generation (shut down on reconnect).
    pub connections: Mutex<Vec<TcpStream>>,
    /// Live sender bandwidth cap in bytes/sec (0 = unlimited), shared with the
    /// engine so `set_bandwidth_limit` can retune an active transfer.
    pub bandwidth: Arc<AtomicU64>,
    /// Set when the transfer is cancelled/failed/reconnecting; interrupts any
    /// in-progress [`BandwidthLimiter::acquire`] sleep.
    pub abort: Arc<AtomicBool>,
}

impl SenderCtx {
    /// Build dispatch tables for a manifest. [bandwidth] is the live sender cap
    /// in bytes/sec (0 = unlimited), shared with the engine for live retuning.
    pub fn new(manifest: SourceManifest, bandwidth: Arc<AtomicU64>) -> Arc<Self> {
        let file_entries: Vec<&msg::ManifestEntry> = manifest
            .entries
            .iter()
            .filter(|e| e.kind == liora_proto::manifest::KIND_FILE)
            .collect();
        let mut file_entry = Vec::with_capacity(file_entries.len());
        let mut file_part_counts = Vec::with_capacity(file_entries.len());
        let mut files = Vec::with_capacity(file_entries.len());
        let mut jobs = Vec::new();
        let mut job_index = HashMap::new();
        for (ord, entry) in file_entries.iter().enumerate() {
            file_entry.push(entry.index);
            file_part_counts.push(entry.part_count);
            files.push(SenderFileShared {
                parts_acked: 0,
                part_hashes: vec![None; entry.part_count as usize],
                complete_sent: false,
                verified: false,
            });
            for p in 0..entry.part_count {
                let idx = jobs.len();
                jobs.push(PartJob {
                    file_ord: ord,
                    entry_index: entry.index,
                    part_index: p,
                });
                job_index.insert((entry.index, p), idx);
            }
        }
        let n = jobs.len();
        Arc::new(SenderCtx {
            manifest,
            file_entry,
            job_index,
            shared: Mutex::new(SenderShared {
                jobs,
                ack_status: vec![None; n],
                acked: vec![false; n],
                attempts: vec![0; n],
                next_job: 0,
                files,
                file_part_counts,
                unacked: 0,
                done_bytes: 0,
                pause_requested: false,
                paused: false,
                cancelled: false,
                fail_reason: None,
                generation: 0,
            }),
            cond: Condvar::new(),
            connections: Mutex::new(Vec::new()),
            bandwidth,
            abort: Arc::new(AtomicBool::new(false)),
        })
    }

    /// Permanently mark the transfer failed (control loop).
    pub fn fail(&self, reason: u32) {
        self.abort.store(true, Ordering::Relaxed);
        let mut st = self.shared.lock().unwrap();
        if st.fail_reason.is_none() {
            st.fail_reason = Some(reason);
        }
        st.cancelled = true;
        self.cond.notify_all();
    }

    /// Report a worker failure only if `generation` is still current.
    pub fn fail_gen(&self, generation: u64, reason: u32) {
        let mut st = self.shared.lock().unwrap();
        if st.generation != generation {
            return;
        }
        self.abort.store(true, Ordering::Relaxed);
        if st.fail_reason.is_none() {
            st.fail_reason = Some(reason);
        }
        st.cancelled = true;
        self.cond.notify_all();
    }

    pub fn current_generation(&self) -> u64 {
        self.shared.lock().unwrap().generation
    }

    /// Transition into reconnect: retire all current workers/data sockets and
    /// return the new generation.
    pub fn begin_reconnect(&self) -> u64 {
        let generation = {
            let mut st = self.shared.lock().unwrap();
            st.generation = st.generation.wrapping_add(1);
            st.unacked = 0;
            for a in st.ack_status.iter_mut() {
                *a = None;
            }
            self.cond.notify_all();
            st.generation
        };
        let list = {
            let mut g = self.connections.lock().unwrap();
            std::mem::take(&mut *g)
        };
        for s in list {
            let _ = s.shutdown(Shutdown::Both);
        }
        generation
    }

    /// Rebuild sender job state from the receiver's authoritative
    /// `TransferState` after a successful resume. Returns the number of files
    /// already fully published (`entry_index < first_incomplete_file`).
    pub fn apply_transfer_state(&self, state: &msg::TransferState) -> u32 {
        let mut st = self.shared.lock().unwrap();
        let n = st.jobs.len();
        for a in st.acked.iter_mut() {
            *a = false;
        }
        for s in st.ack_status.iter_mut() {
            *s = None;
        }
        st.next_job = 0;
        st.unacked = 0;
        st.done_bytes = 0;
        st.fail_reason = None;
        for f in st.files.iter_mut() {
            f.parts_acked = 0;
            f.complete_sent = false;
            f.verified = false;
        }
        let mut published = 0u32;
        for ord in 0..st.files.len() {
            let entry_index = self.file_entry[ord];
            let pc = st.file_part_counts[ord];
            let size = self.manifest.files[ord].size;
            let mut mark_part = |st: &mut SenderShared, p: u64| {
                if let Some(&idx) = self.job_index.get(&(entry_index, p)) {
                    if idx < n && !st.acked[idx] {
                        st.acked[idx] = true;
                        st.files[ord].parts_acked += 1;
                        st.done_bytes += expected_part_len(size, pc, p);
                    }
                }
            };
            if entry_index < state.first_incomplete_file {
                for p in 0..pc {
                    mark_part(&mut st, p);
                }
                st.files[ord].parts_acked = pc;
                st.files[ord].complete_sent = true;
                st.files[ord].verified = true;
                published += 1;
                continue;
            }
            if let Some(fp) = state.files.iter().find(|f| f.file_index == entry_index) {
                for r in &fp.verified_parts {
                    let start = r.start.min(pc);
                    let end = r.start.saturating_add(r.count).min(pc);
                    for p in start..end {
                        mark_part(&mut st, p);
                    }
                }
                if st.files[ord].parts_acked >= pc {
                    // Root-verified / all parts present: let the main loop
                    // re-send FileComplete so publish completes idempotently.
                    st.files[ord].complete_sent = false;
                }
            }
        }
        self.cond.notify_all();
        published
    }

    /// Stop all workers (cancel/cleanup).
    pub fn cancel(&self) {
        self.abort.store(true, Ordering::Relaxed);
        let mut st = self.shared.lock().unwrap();
        st.cancelled = true;
        self.cond.notify_all();
    }

    /// Route one `PartAck` from the control loop into worker state.
    /// Returns false when the ack does not match an outstanding part.
    pub fn on_part_ack(&self, file_index: u32, part_index: u64, status: u8) -> bool {
        let mut st = self.shared.lock().unwrap();
        let Some(&idx) = self.job_index.get(&(file_index, part_index)) else {
            return false;
        };
        let (file_ord, part) = {
            let j = &st.jobs[idx];
            (j.file_ord, j.part_index)
        };
        st.unacked = st.unacked.saturating_sub(1);
        if status == 1 && !st.acked[idx] {
            st.acked[idx] = true;
            if let Some(f) = st.files.get_mut(file_ord) {
                f.parts_acked += 1;
            }
            let size = self.manifest.files[file_ord].size;
            let pc = st.file_part_counts[file_ord];
            st.done_bytes += expected_part_len(size, pc, part);
        }
        st.ack_status[idx] = Some(status);
        self.cond.notify_all();
        true
    }

    /// Request a pause: workers stop picking new parts.
    pub fn request_pause(&self) {
        let mut st = self.shared.lock().unwrap();
        st.pause_requested = true;
        self.cond.notify_all();
    }

    /// Fully paused after draining (no DATA may be sent).
    pub fn mark_paused(&self) {
        let mut st = self.shared.lock().unwrap();
        st.paused = true;
        self.cond.notify_all();
    }

    /// Resume dispatching.
    pub fn resume(&self) {
        let mut st = self.shared.lock().unwrap();
        st.pause_requested = false;
        st.paused = false;
        self.cond.notify_all();
    }

    /// True once every job has been acked OK at least once.
    pub fn all_acked(&self) -> bool {
        let st = self.shared.lock().unwrap();
        st.acked.iter().all(|a| *a)
    }
}

fn connect_one(
    ip: Ipv4Addr,
    port: u16,
    pin: &[u8; 32],
    allow_loopback: bool,
    alpn: &[u8],
) -> Result<TlsConn, String> {
    let allowed = (allow_loopback && ip.is_loopback()) || liora_discovery::is_local_lan_target(ip);
    if !allowed {
        return Err("endpoint outside local LAN scope".into());
    }
    let sock =
        TcpStream::connect_timeout(&SocketAddr::from((ip, port)), Duration::from_millis(1500))
            .map_err(|e| format!("connect: {e}"))?;
    let _ = sock.set_nodelay(true);
    let _ = sock.set_read_timeout(Some(Duration::from_millis(4000)));
    let _ = sock.set_write_timeout(Some(Duration::from_millis(4000)));
    let (cfg, obs) = tls::client_config(Some(*pin), alpn).map_err(|e| e.to_string())?;
    let conn = tls::client_connection(cfg).map_err(|e| e.to_string())?;
    let mut tls_conn = TlsConn::client(conn, sock);
    tls_conn.finish_handshake(Duration::from_millis(4500))?;
    if tls_conn.alpn() != Some(alpn) {
        return Err("ALPN mismatch".into());
    }
    let observed = tls::observed_spki(&obs).ok_or_else(|| "no observed SPKI".to_string())?;
    if !ct_eq(&observed, pin) {
        return Err("SPKI pin mismatch".into());
    }
    let _ = tls_conn
        .socket()
        .set_read_timeout(Some(Duration::from_secs(15)));
    let _ = tls_conn
        .socket()
        .set_write_timeout(Some(Duration::from_secs(30)));
    Ok(tls_conn)
}

fn connect_data_channel(
    addresses: &[Ipv4Addr],
    port: u16,
    pin: &[u8; 32],
    allow_loopback: bool,
) -> Result<TlsConn, String> {
    let mut last = String::from("no reachable data address");
    for ip in addresses {
        match connect_one(*ip, port, pin, allow_loopback, ALPN_DATA) {
            Ok(c) => return Ok(c),
            Err(e) => last = e,
        }
    }
    Err(last)
}

/// Connect to the receiver's data listener using the resume control ALPN,
/// pinned to the data certificate SPKI (doc 06 §10.3).
pub(crate) fn connect_control_resume(
    addresses: &[Ipv4Addr],
    port: u16,
    pin: &[u8; 32],
    allow_loopback: bool,
) -> Result<TlsConn, String> {
    let mut last = String::from("no reachable data address");
    for ip in addresses {
        match connect_one(*ip, port, pin, allow_loopback, ALPN_CTRL) {
            Ok(c) => return Ok(c),
            Err(e) => last = e,
        }
    }
    Err(last)
}

/// Cached open handle for one outgoing source file.
struct SourceHandle {
    file: File,
    modified: Option<SystemTime>,
}

/// Read one part into `buf` (resized/zero-filled only while growing) using a
/// per-worker handle cache. For a 30 GB file this turns ~7,680 open+stat
/// syscalls and 4 MiB allocations into one open and one buffer per stream.
fn read_source_part_into(
    path: &Path,
    size: u64,
    part_index: u64,
    handles: &mut HashMap<PathBuf, SourceHandle>,
    buf: &mut Vec<u8>,
) -> Result<(), String> {
    let part_count = size.div_ceil(u64::from(PART_SIZE));
    let expect = expected_part_len(size, part_count, part_index) as usize;
    let offset = part_index
        .checked_mul(u64::from(PART_SIZE))
        .ok_or_else(|| "part offset overflow".to_string())?;
    if !handles.contains_key(path) {
        // Bound the number of cached descriptors for trees with many small files.
        if handles.len() >= 32 {
            handles.clear();
        }
        let file = File::open(path).map_err(|e| format!("open source: {e}"))?;
        let meta = file.metadata().map_err(|e| format!("stat source: {e}"))?;
        if meta.len() != size {
            return Err("source file changed".into());
        }
        handles.insert(
            path.to_path_buf(),
            SourceHandle {
                file,
                modified: meta.modified().ok(),
            },
        );
    }
    let entry = handles.get_mut(path).expect("handle inserted above");
    // A cheap fstat on the already-open descriptor detects truncation or
    // replacement during transfer without reopening the path per part.
    let meta = entry
        .file
        .metadata()
        .map_err(|e| format!("stat source: {e}"))?;
    if meta.len() != size || meta.modified().ok() != entry.modified {
        return Err("source file changed".into());
    }
    if buf.len() < expect {
        buf.resize(expect, 0);
    }
    entry
        .file
        .seek(SeekFrom::Start(offset))
        .map_err(|e| format!("seek source: {e}"))?;
    entry
        .file
        .read_exact(&mut buf[..expect])
        .map_err(|e| format!("read source: {e}"))?;
    Ok(())
}

/// Sender data-stream worker: authenticates one ticket and dispatches parts.
#[allow(clippy::too_many_arguments)]
pub(crate) fn sender_worker(
    ctx: Arc<SenderCtx>,
    session_id: [u8; 16],
    exporter_d: [u8; 32],
    addresses: Vec<Ipv4Addr>,
    port: u16,
    pin: [u8; 32],
    ticket_id: Vec<u8>,
    mut ticket_secret: Vec<u8>,
    stream_id: u32,
    allow_loopback: bool,
    generation: u64,
) {
    let mut tid = [0u8; 16];
    if ticket_id.len() != 16 || ticket_secret.len() != 32 {
        ctx.fail_gen(generation, 2004);
        return;
    }
    tid.copy_from_slice(&ticket_id);
    let mut secret = [0u8; 32];
    secret.copy_from_slice(&ticket_secret);
    ticket_secret.zeroize();

    wdbg!("sender worker stream={stream_id} connecting to {addresses:?}:{port}");
    let mut conn = match connect_data_channel(&addresses, port, &pin, allow_loopback) {
        Ok(c) => c,
        Err(e) => {
            wdbg!("sender worker stream={stream_id} CONNECT FAILED: {e}");
            ctx.fail_gen(generation, 2004);
            return;
        }
    };
    if ctx.current_generation() != generation {
        return;
    }
    if let Ok(clone) = conn.socket().try_clone() {
        ctx.connections.lock().unwrap().push(clone);
    }
    wdbg!("sender worker stream={stream_id} TLS connected");

    // DataAuth (c2s).
    let mac = data_auth_mac(
        &secret,
        b"liora/1 data auth c2s",
        &exporter_d,
        &session_id,
        &tid,
        stream_id,
    );
    let auth = msg::DataAuth {
        session_id: session_id.to_vec(),
        ticket_id: tid.to_vec(),
        stream_id,
        mac: mac.to_vec(),
    };
    if write_auth_frame(&mut conn, DATA_AUTH_FRAME_TYPE, &auth.encode_to_vec()).is_err() {
        ctx.fail_gen(generation, 2004);
        return;
    }
    let ok = match frame_read(&mut conn) {
        Some(DataFrame::Auth { frame_type, body }) if frame_type == DATA_AUTH_OK_FRAME_TYPE => {
            match msg::DataAuthOk::decode(body.as_slice()) {
                Ok(ok) => ok,
                Err(_) => {
                    ctx.fail_gen(generation, 2004);
                    return;
                }
            }
        }
        _ => {
            ctx.fail_gen(generation, 2004);
            return;
        }
    };
    let expected_s2c = data_auth_mac(
        &secret,
        b"liora/1 data auth s2c",
        &exporter_d,
        &session_id,
        &tid,
        stream_id,
    );
    if ok.initial_credits < 1 || ok.mac.len() != 32 || !ct_eq(&ok.mac, &expected_s2c) {
        wdbg!("sender worker stream={stream_id} DataAuthOk verification FAILED");
        ctx.fail_gen(generation, 2004);
        return;
    }
    // Pipeline depth granted by the receiver in DataAuthOk. Keep up to
    // `pipeline_depth` parts in flight and refill a slot as soon as any
    // PartAck arrives (sliding window) instead of waiting for a whole batch to
    // drain, so the stream never pauses at batch boundaries.
    let pipeline_depth = ok.initial_credits.max(1) as usize;
    secret.zeroize();
    wdbg!("sender worker stream={stream_id} DataAuth ok, pipeline depth {pipeline_depth}");

    // Reused per-stream state:
    // - `payload` holds one part at a time (one allocation per stream).
    // - `handles` caches open source descriptors (one open per file, not per part).
    // - `in_flight` is the sliding window of dispatched parts.
    let mut payload: Vec<u8> = Vec::new();
    let mut handles: HashMap<PathBuf, SourceHandle> = HashMap::new();
    let mut in_flight: Vec<usize> = Vec::with_capacity(pipeline_depth);
    let mut retry_queue: Vec<usize> = Vec::new();
    // Paces part dispatch to the live bandwidth cap (0 = unlimited). Reads the
    // shared atomic so `set_bandwidth_limit` retunes this stream on the fly.
    let limiter = BandwidthLimiter::new(ctx.bandwidth.clone(), ctx.abort.clone());
    let mut done_picking;

    loop {
        // Reap every ack that has arrived for this stream's in-flight window.
        {
            let mut st = ctx.shared.lock().unwrap();
            if st.generation != generation || st.cancelled || st.fail_reason.is_some() {
                return;
            }
            let mut i = 0;
            while i < in_flight.len() {
                let idx = in_flight[i];
                if let Some(status) = st.ack_status[idx].take() {
                    in_flight.swap_remove(i);
                    if status == 2 {
                        st.attempts[idx] = st.attempts[idx].saturating_add(1);
                        if st.attempts[idx] >= 3 {
                            if st.fail_reason.is_none() {
                                st.fail_reason = Some(2005);
                            }
                            st.cancelled = true;
                            ctx.cond.notify_all();
                            return;
                        }
                        retry_queue.push(idx);
                    }
                } else {
                    i += 1;
                }
            }
        }

        // Dispatch phase: fill free window slots.
        done_picking = false;
        while in_flight.len() < pipeline_depth {
            let picked: Option<Option<usize>> = {
                let mut st = ctx.shared.lock().unwrap();
                if st.generation != generation || st.cancelled || st.fail_reason.is_some() {
                    return;
                }
                if st.paused || st.pause_requested {
                    None
                } else {
                    loop {
                        if let Some(j) = retry_queue.pop() {
                            if !st.acked[j] {
                                st.unacked += 1;
                                break Some(Some(j));
                            }
                            continue;
                        }
                        while st.next_job < st.jobs.len() && st.acked[st.next_job] {
                            st.next_job += 1;
                        }
                        if st.next_job >= st.jobs.len() {
                            done_picking = true;
                            break Some(None);
                        }
                        let idx = st.next_job;
                        st.next_job += 1;
                        st.unacked += 1;
                        break Some(Some(idx));
                    }
                }
            };
            let job_idx = match picked {
                None => break,       // paused
                Some(None) => break, // no work left to dispatch
                Some(Some(idx)) => idx,
            };
            let (file_ord, entry_index, part_index, part_count) = {
                let st = ctx.shared.lock().unwrap();
                let j = &st.jobs[job_idx];
                (
                    j.file_ord,
                    j.entry_index,
                    j.part_index,
                    st.file_part_counts[j.file_ord],
                )
            };
            let sf = &ctx.manifest.files[file_ord];
            let size = sf.size;
            if read_source_part_into(
                &sf.absolute_path,
                size,
                part_index,
                &mut handles,
                &mut payload,
            )
            .is_err()
            {
                {
                    let mut st = ctx.shared.lock().unwrap();
                    if st.generation == generation {
                        st.unacked = st.unacked.saturating_sub(1);
                    }
                }
                ctx.fail_gen(generation, 2007);
                return;
            }
            let expect = expected_part_len(size, part_count, part_index) as usize;
            let part = &payload[..expect];
            // Throttle to the bandwidth cap before committing this part. The
            // cancelled/generation check just below catches an abort that
            // arrives while we were waiting for credit.
            limiter.acquire(part.len());
            let hash = liora_transfer::hash_part(part);
            {
                let mut st = ctx.shared.lock().unwrap();
                if st.generation != generation || st.cancelled || st.fail_reason.is_some() {
                    return;
                }
                st.files[file_ord].part_hashes[part_index as usize] = Some(hash);
            }
            let header = DataHeader {
                file_index: entry_index,
                part_index,
                payload_len: part.len() as u32,
                part_hash: hash,
            };
            let prefix = match framing::data_frame_prefix(&header, part) {
                Ok(p) => p,
                Err(_) => {
                    let mut st = ctx.shared.lock().unwrap();
                    if st.generation == generation {
                        st.unacked = st.unacked.saturating_sub(1);
                    }
                    drop(st);
                    ctx.fail_gen(generation, 2014);
                    return;
                }
            };
            // Zero-copy framing: 61-byte prefix + payload straight into TLS,
            // then one flush for the whole part (no 4 MiB frame copy).
            if conn
                .write_all(&prefix)
                .and_then(|_| conn.write_all(part))
                .and_then(|_| conn.flush())
                .is_err()
            {
                wdbg!(
                    "sender worker stream={stream_id} DATA write failed file={entry_index} part={part_index}"
                );
                {
                    let mut st = ctx.shared.lock().unwrap();
                    if st.generation == generation {
                        st.unacked = st.unacked.saturating_sub(1);
                    }
                }
                ctx.fail_gen(generation, 2014);
                return;
            }
            wdbg!(
                "sender worker stream={stream_id} DATA sent file={entry_index} part={part_index} len={}",
                part.len()
            );
            in_flight.push(job_idx);
        }

        if done_picking && in_flight.is_empty() {
            return;
        }

        // Wait for an ack or a state change (short timeout for resilience).
        {
            let st = ctx.shared.lock().unwrap();
            if st.generation != generation || st.cancelled || st.fail_reason.is_some() {
                return;
            }
            let any_ack = in_flight.iter().any(|&idx| st.ack_status[idx].is_some());
            if !any_ack {
                let _ = ctx
                    .cond
                    .wait_timeout(st, Duration::from_millis(200))
                    .unwrap();
            }
        }
    }
}
fn frame_read(conn: &mut TlsConn) -> Option<DataFrame> {
    match framing::read_data_frame(conn) {
        Ok(f) => Some(f),
        Err(_) => None,
    }
}

// ---------------------------------------------------------------------------
// Receiver
// ---------------------------------------------------------------------------

/// One unused (or consumed) data ticket.
pub(crate) struct TicketState {
    pub secret: [u8; 32],
    pub used: bool,
    pub created: Instant,
}

impl Drop for TicketState {
    fn drop(&mut self) {
        self.secret.zeroize();
    }
}

/// A fatal receiver-side problem detected by a data worker.
#[derive(Clone, Debug)]
pub(crate) struct Fatal {
    /// Post-auth reason code (doc 06 Â§11.2).
    pub code: u32,
    /// Send GoAway{PROTOCOL_ERROR} instead of an Error frame.
    pub goaway: bool,
    /// File index for FileVerified failure statuses.
    pub file_index: Option<u32>,
    /// FileVerified status (2 integrity, 3 storage).
    pub status: Option<u32>,
}

/// Verified-part bookkeeping for one pending file.
pub(crate) struct RecvParts {
    pub verified: Vec<Option<[u8; 32]>>,
    pub count: u64,
    pub verified_count: u64,
}

/// One pending file on the receiver.
pub(crate) struct RecvFile {
    pub entry: msg::ManifestEntry,
    pub pending_path: PathBuf,
    pub file: Mutex<Option<File>>,
    pub parts: Mutex<RecvParts>,
    pub classification: Mutex<Option<Classification>>,
    pub published: AtomicBool,
}

/// A candidate control connection presented on the data listener with ALPN
/// `liora-ctrl/1` carrying a first `ResumeAuth` envelope (doc 06 §10.3).
pub(crate) struct ResumeCandidate {
    pub tls: TlsConn,
    pub exporter_r: [u8; 32],
    pub auth: msg::ResumeAuth,
    pub epoch: u32,
}

/// Receiver transfer state shared with data workers.
pub(crate) struct ReceiverShared {
    pub session_id: [u8; 16],
    pub exporter_d: [u8; 32],
    pub out_tx: mpsc::Sender<msg::envelope::Body>,
    /// Current transfer epoch (bumped on every successful resume).
    pub epoch: AtomicU32,
    /// True while the session is inside a reconnect/grace window.
    pub reconnecting: AtomicBool,
    /// Delivers resume candidates from the data listener to the session loop.
    pub resume_tx: mpsc::Sender<ResumeCandidate>,
    pub files: HashMap<u32, Arc<RecvFile>>,
    pub file_order: Vec<u32>,
    pub tickets: Mutex<HashMap<[u8; 16], TicketState>>,
    pub active_streams: Mutex<HashSet<u32>>,
    pub connections: Mutex<Vec<TcpStream>>,
    pub danger: Mutex<Option<u32>>,
    pub fatal: Mutex<Option<Fatal>>,
    pub verified_bytes: AtomicU64,
    pub paused: AtomicBool,
    pub cancelled: AtomicBool,
    pub stop: Arc<AtomicBool>,
    pub data_addresses: Vec<[u8; 4]>,
    pub data_port: u16,
    pub data_cert_pin: [u8; 32],
}

impl ReceiverShared {
    /// Replace all data tickets with 8 fresh ones (old-epoch tickets are
    /// revoked by clearing the map first).
    pub fn rotate_tickets(&self) -> Result<(), String> {
        let mut map = self.tickets.lock().unwrap();
        map.clear();
        let mut seen: HashSet<[u8; 16]> = HashSet::new();
        for _ in 0..8 {
            let mut tid = [0u8; 16];
            loop {
                tid = liora_crypto::rng::bytes::<16>().map_err(|e| e.to_string())?;
                if seen.insert(tid) {
                    break;
                }
            }
            let secret = liora_crypto::rng::bytes::<32>().map_err(|e| e.to_string())?;
            map.insert(
                tid,
                TicketState {
                    secret,
                    used: false,
                    created: Instant::now(),
                },
            );
        }
        Ok(())
    }

    /// Retire the old epoch: revoke tickets, abort old data sockets and
    /// clear stream slots. Pending files and verified part state are kept.
    pub fn retire_old_epoch(&self, new_epoch: u32) {
        self.epoch.store(new_epoch, Ordering::SeqCst);
        self.reconnecting.store(false, Ordering::SeqCst);
        self.tickets.lock().unwrap().clear();
        self.shutdown_connections();
        self.active_streams.lock().unwrap().clear();
    }

    /// Record a fatal condition (first one wins).
    pub fn report_fatal(&self, fatal: Fatal) {
        let mut g = self.fatal.lock().unwrap();
        if g.is_none() {
            *g = Some(fatal);
        }
    }

    /// Tear down all data sockets (wakes blocked worker reads).
    pub fn shutdown_connections(&self) {
        let list = self.connections.lock().unwrap();
        for s in list.iter() {
            let _ = s.shutdown(Shutdown::Both);
        }
    }
}

/// Spawn the receiver's data-channel accept loop.
pub(crate) fn spawn_data_listener(
    listener: TcpListener,
    server_cfg: Arc<rustls::ServerConfig>,
    ctx: Arc<ReceiverShared>,
) {
    let stop = ctx.stop.clone();
    let _ = thread::Builder::new()
        .name("liora-data-accept".into())
        .spawn(move || {
            let _ = listener.set_nonblocking(true);
            while !stop.load(Ordering::SeqCst) {
                match listener.accept() {
                    Ok((stream, _)) => {
                        if ctx.cancelled.load(Ordering::SeqCst) {
                            break;
                        }
                        let ctx = ctx.clone();
                        let cfg = server_cfg.clone();
                        wdbg!("receiver data listener: accepted connection");
                        let _ = thread::Builder::new()
                            .name("liora-data-conn".into())
                            .spawn(move || {
                                let _ = stream.set_nodelay(true);
                                // The listener is non-blocking; force blocking I/O.
                                let _ = stream.set_nonblocking(false);
                                let _ = stream.set_read_timeout(Some(Duration::from_millis(5000)));
                                let _ = stream.set_write_timeout(Some(Duration::from_millis(5000)));
                                let Ok(conn) = tls::server_connection(cfg) else {
                                    wdbg!("receiver data conn: server_connection failed");
                                    return;
                                };
                                let mut tls_conn = TlsConn::server(conn, stream);
                                if tls_conn.finish_handshake(Duration::from_millis(5000)).is_err() {
                                    wdbg!("receiver data conn: TLS handshake failed");
                                    return;
                                }
                                let alpn = tls_conn.alpn().map(|a| a.to_vec());
                                if alpn.as_deref() == Some(ALPN_CTRL) {
                                    // Resume control connection (doc 06 §10.3).
                                    let _ = tls_conn.socket().set_read_timeout(Some(Duration::from_millis(3000)));
                                    let _ = tls_conn.socket().set_write_timeout(Some(Duration::from_secs(3)));
                                    let Ok(raw) = liora_proto::framing::read_control_envelope(&mut tls_conn) else {
                                        return;
                                    };
                                    let Ok(env) = liora_proto::framing::parse_envelope(&raw) else {
                                        return;
                                    };
                                    if env.seq != 0 {
                                        let _ = crate::tlsconn::write_raw_goaway(&mut tls_conn, env.epoch, 1004);
                                        return;
                                    }
                                    let Some(msg::envelope::Body::ResumeAuth(auth)) = env.body else {
                                        let _ = crate::tlsconn::write_raw_goaway(&mut tls_conn, env.epoch, 1004);
                                        return;
                                    };
                                    let mut ctx_ctx = Vec::with_capacity(EXPORTER_CONTEXT_RESUME_PREFIX.len() + 16);
                                    ctx_ctx.extend_from_slice(EXPORTER_CONTEXT_RESUME_PREFIX);
                                    ctx_ctx.extend_from_slice(&ctx.session_id);
                                    let Ok(exporter_r) = tls_conn.export(EXPORTER_LABEL_BIND, &ctx_ctx) else {
                                        return;
                                    };
                                    let cand = ResumeCandidate {
                                        tls: tls_conn,
                                        exporter_r,
                                        auth,
                                        epoch: env.epoch,
                                    };
                                    let _ = ctx.resume_tx.send(cand);
                                    return;
                                }
                                if alpn.as_deref() != Some(ALPN_DATA) {
                                    wdbg!("receiver data conn: ALPN mismatch");
                                    return;
                                }
                                let worker_epoch = ctx.epoch.load(Ordering::SeqCst);
                                if ctx.reconnecting.load(Ordering::SeqCst) {
                                    return;
                                }
                                if let Ok(clone) = tls_conn.socket().try_clone() {
                                    ctx.connections.lock().unwrap().push(clone);
                                }
                                let _ = tls_conn.socket().set_write_timeout(Some(Duration::from_secs(20)));
                                // `finish_handshake` left a 15 ms read timeout for
                                // polled control I/O; data workers must instead
                                // block until a frame arrives (pauses can stall the
                                // sender indefinitely). The socket is shut down on
                                // cleanup/cancel, and the sender closes on
                                // completion, so a blocked read always wakes.
                                tls_conn.set_read_timeout(None);
                                if ctx.cancelled.load(Ordering::SeqCst) {
                                    return;
                                }
                                wdbg!("receiver data conn: TLS ready, entering worker epoch={worker_epoch}");
                                receiver_data_worker(tls_conn, ctx, worker_epoch);
                            });
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(10));
                    }
                    Err(_) => thread::sleep(Duration::from_millis(10)),
                }
            }
        });
}

fn recv_frame(conn: &mut TlsConn) -> Option<DataFrame> {
    match framing::read_data_frame(conn) {
        Ok(f) => Some(f),
        Err(e) => {
            wdbg!("recv_frame error: {e:?}");
            None
        }
    }
}

fn send_part_ack(ctx: &ReceiverShared, stream_id: u32, file_index: u32, part_index: u64, ok: bool) {
    let body = msg::envelope::Body::PartAck(msg::PartAck {
        stream_id,
        file_index,
        part_index,
        status: if ok { 1 } else { 2 },
        credits_returned: 1,
    });
    let _ = ctx.out_tx.send(body);
}

fn receiver_data_worker(mut conn: TlsConn, ctx: Arc<ReceiverShared>, worker_epoch: u32) {
    if ctx.reconnecting.load(Ordering::SeqCst) || ctx.epoch.load(Ordering::SeqCst) != worker_epoch {
        return;
    }
    let first = recv_frame(&mut conn);
    let Some(DataFrame::Auth { frame_type, body }) = first else {
        wdbg!("receiver worker: expected DATA_AUTH, got {first:?}");
        return;
    };
    if frame_type != DATA_AUTH_FRAME_TYPE {
        send_data_error(&mut conn, 2009);
        return;
    }
    let Ok(auth) = msg::DataAuth::decode(body.as_slice()) else {
        send_data_error(&mut conn, 2004);
        return;
    };
    wdbg!(
        "receiver worker: DataAuth stream={} session_match={}",
        auth.stream_id,
        auth.session_id.as_slice() == ctx.session_id
    );
    if auth.session_id.as_slice() != ctx.session_id
        || auth.ticket_id.len() != 16
        || auth.mac.len() != 32
        || auth.stream_id > 7
        || ctx.epoch.load(Ordering::SeqCst) != worker_epoch
        || ctx.reconnecting.load(Ordering::SeqCst)
    {
        wdbg!("receiver worker: DataAuth malformed");
        send_data_error(&mut conn, 2004);
        return;
    }
    let mut tid = [0u8; 16];
    tid.copy_from_slice(&auth.ticket_id);
    let secret = {
        let tickets = ctx.tickets.lock().unwrap();
        match tickets.get(&tid) {
            Some(t) if !t.used && t.created.elapsed() < Duration::from_secs(600) => Some(t.secret),
            _ => None,
        }
    };
    let Some(secret) = secret else {
        send_data_error(&mut conn, 2004);
        return;
    };
    let expected = data_auth_mac(
        &secret,
        b"liora/1 data auth c2s",
        &ctx.exporter_d,
        &ctx.session_id,
        &tid,
        auth.stream_id,
    );
    if !ct_eq(&auth.mac, &expected) {
        wdbg!("receiver worker: DataAuth MAC mismatch");
        send_data_error(&mut conn, 2004);
        return;
    }
    // Consume the ticket atomically.
    let consumed = {
        let mut tickets = ctx.tickets.lock().unwrap();
        match tickets.get_mut(&tid) {
            Some(t) if !t.used => {
                t.used = true;
                true
            }
            _ => false,
        }
    };
    if !consumed {
        send_data_error(&mut conn, 2004);
        return;
    }
    let inserted = {
        let mut active = ctx.active_streams.lock().unwrap();
        if active.contains(&auth.stream_id) {
            false
        } else {
            active.insert(auth.stream_id);
            true
        }
    };
    if !inserted {
        send_data_error(&mut conn, 2004);
        return;
    }
    let ok_mac = data_auth_mac(
        &secret,
        b"liora/1 data auth s2c",
        &ctx.exporter_d,
        &ctx.session_id,
        &tid,
        auth.stream_id,
    );
    let ok_msg = msg::DataAuthOk {
        initial_credits: 8,
        mac: ok_mac.to_vec(),
    };
    if write_auth_frame(&mut conn, DATA_AUTH_OK_FRAME_TYPE, &ok_msg.encode_to_vec()).is_err() {
        ctx.active_streams.lock().unwrap().remove(&auth.stream_id);
        return;
    }
    wdbg!(
        "receiver worker: stream={} authenticated, DataAuthOk sent",
        auth.stream_id
    );

    let stream_id = auth.stream_id;
    // One reusable receive buffer per data stream (4 MiB max): avoids a
    // zero-filled 4 MiB allocation for every part across a huge transfer.
    let mut payload_buf: Vec<u8> = Vec::new();
    loop {
        if ctx.cancelled.load(Ordering::SeqCst)
            || ctx.reconnecting.load(Ordering::SeqCst)
            || ctx.epoch.load(Ordering::SeqCst) != worker_epoch
        {
            break;
        }
        let Some(frame) = recv_frame(&mut conn) else {
            wdbg!("receiver worker: stream={stream_id} frame read ended");
            break;
        };
        match frame {
            DataFrame::Data { header } => {
                let payload_len = header.payload_len as usize;
                if payload_len == 0 || payload_len > PART_SIZE as usize {
                    break;
                }
                if payload_buf.len() < payload_len {
                    payload_buf.resize(payload_len, 0);
                }
                {
                    let payload = &mut payload_buf[..payload_len];
                    if read_exact_retry(&mut conn, payload).is_err() {
                        break;
                    }
                }
                if ctx.paused.load(Ordering::SeqCst) {
                    ctx.report_fatal(Fatal {
                        code: 2009,
                        goaway: true,
                        file_index: None,
                        status: None,
                    });
                    break;
                }
                let payload = &payload_buf[..payload_len];
                if !process_data_frame(&ctx, stream_id, header, payload, worker_epoch) {
                    break;
                }
            }
            DataFrame::Auth { frame_type, .. } => {
                if frame_type == DATA_ERROR_FRAME_TYPE {
                    break;
                }
                ctx.report_fatal(Fatal {
                    code: 2009,
                    goaway: true,
                    file_index: None,
                    status: None,
                });
                break;
            }
        }
    }
    ctx.active_streams.lock().unwrap().remove(&stream_id);
}

fn read_exact_retry(conn: &mut TlsConn, buf: &mut [u8]) -> std::io::Result<()> {
    let mut off = 0;
    while off < buf.len() {
        match conn.read(&mut buf[off..]) {
            Ok(0) => {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::UnexpectedEof,
                    "eof",
                ));
            }
            Ok(n) => off += n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

/// Write `data` at an absolute file offset without relying on the shared file
/// cursor, so concurrent streams can write different parts of the same pending
/// file without holding a lock across the I/O.
#[cfg(unix)]
fn write_part_at(file: &File, offset: u64, data: &[u8]) -> std::io::Result<()> {
    use std::os::unix::fs::FileExt;
    file.write_all_at(data, offset)
}

#[cfg(windows)]
fn write_part_at(file: &File, offset: u64, data: &[u8]) -> std::io::Result<()> {
    use std::io;
    use std::os::windows::fs::FileExt;
    let mut written = 0usize;
    while written < data.len() {
        match file.seek_write(&data[written..], offset + written as u64) {
            Ok(0) => {
                return Err(io::Error::new(
                    io::ErrorKind::WriteZero,
                    "seek_write returned zero",
                ));
            }
            Ok(n) => written += n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

/// Validate and process one DATA frame; returns false to close the stream.
fn process_data_frame(
    ctx: &ReceiverShared,
    stream_id: u32,
    header: DataHeader,
    payload: &[u8],
    worker_epoch: u32,
) -> bool {
    if ctx.epoch.load(Ordering::SeqCst) != worker_epoch || ctx.reconnecting.load(Ordering::SeqCst) {
        return false;
    }
    let Some(file) = ctx.files.get(&header.file_index).cloned() else {
        ctx.report_fatal(Fatal {
            code: 2009,
            goaway: true,
            file_index: None,
            status: None,
        });
        return false;
    };
    let entry = file.entry.clone();
    if header.part_index >= entry.part_count {
        ctx.report_fatal(Fatal {
            code: 2009,
            goaway: true,
            file_index: None,
            status: None,
        });
        return false;
    }
    let expected = expected_part_len(entry.size, entry.part_count, header.part_index);
    if payload.len() as u64 != expected {
        send_part_ack(ctx, stream_id, header.file_index, header.part_index, false);
        return true;
    }
    let hash = liora_transfer::hash_part(payload);
    if hash != header.part_hash {
        send_part_ack(ctx, stream_id, header.file_index, header.part_index, false);
        return true;
    }
    if file.published.load(Ordering::SeqCst) {
        send_part_ack(ctx, stream_id, header.file_index, header.part_index, true);
        return true;
    }

    // Arrival-time dangerous-content gate on the first bytes (part 0).
    if header.part_index == 0 && entry.size > 0 {
        let name = file_name(&entry.relative_path);
        let head_len = payload.len().min(liora_transfer::CLASSIFY_HEAD_BYTES);
        let head = &payload[..head_len];
        let (_, ext_flags, _) = liora_storage::classify_extension(name);
        let cls = liora_storage::classify(name, head);
        if must_block_undisclosed(ext_flags, entry.declared_flags, cls.flags) {
            let mut d = ctx.danger.lock().unwrap();
            if d.is_none() {
                *d = Some(entry.index);
            }
            return false;
        }
        let mut c = file.classification.lock().unwrap();
        if c.is_none() {
            *c = Some(cls);
        }
    }

    let already = {
        let parts = file.parts.lock().unwrap();
        // NB: `verified` is `Vec<Option<[u8;32]>>`; `.get(i)` yields
        // `Some(&Option<..>)` for any in-range index, so we must inspect the
        // inner option to know whether the part was truly verified.
        parts
            .verified
            .get(header.part_index as usize)
            .map(|h| h.is_some())
            .unwrap_or(false)
    };
    if already {
        send_part_ack(ctx, stream_id, header.file_index, header.part_index, true);
        return true;
    }

    // Write the part at its positional offset. The file lock is only held to
    // lazily open the handle and clone it; the 4 MiB write itself uses
    // positional I/O without the lock so streams sharing a large file write
    // concurrently instead of serializing behind one mutex.
    let offset = header.part_index.saturating_mul(u64::from(PART_SIZE));
    let handle = {
        let mut fh_guard = file.file.lock().unwrap();
        if fh_guard.is_none() {
            match OpenOptions::new()
                .read(true)
                .write(true)
                .create(true)
                .truncate(false)
                .open(&file.pending_path)
            {
                Ok(f) => *fh_guard = Some(f),
                Err(_) => {
                    ctx.report_fatal(Fatal {
                        code: 2006,
                        goaway: false,
                        file_index: Some(entry.index),
                        status: Some(3),
                    });
                    return false;
                }
            }
        }
        match fh_guard.as_ref().unwrap().try_clone() {
            Ok(h) => h,
            Err(_) => {
                ctx.report_fatal(Fatal {
                    code: 2006,
                    goaway: false,
                    file_index: Some(entry.index),
                    status: Some(3),
                });
                return false;
            }
        }
    };
    if write_part_at(&handle, offset, payload).is_err() {
        ctx.report_fatal(Fatal {
            code: 2006,
            goaway: false,
            file_index: Some(entry.index),
            status: Some(3),
        });
        return false;
    }
    let first_verify = {
        let mut parts = file.parts.lock().unwrap();
        let seen = parts
            .verified
            .get(header.part_index as usize)
            .map(|h| h.is_some())
            .unwrap_or(false);
        if seen {
            false
        } else {
            if let Some(h) = parts.verified.get_mut(header.part_index as usize) {
                *h = Some(hash);
            }
            parts.verified_count += 1;
            wdbg!(
                "receiver: wrote part file={} part={} verified_count={}/{}",
                header.file_index,
                header.part_index,
                parts.verified_count,
                parts.count
            );
            true
        }
    };
    if first_verify {
        ctx.verified_bytes
            .fetch_add(payload.len() as u64, Ordering::SeqCst);
    }
    send_part_ack(ctx, stream_id, header.file_index, header.part_index, true);
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use liora_proto::framing::PART_SIZE;

    #[test]
    fn limiter_unlimited_is_instant() {
        let bps = Arc::new(AtomicU64::new(0)); // 0 = unlimited
        let abort = Arc::new(AtomicBool::new(false));
        let limiter = BandwidthLimiter::new(bps, abort);
        let start = Instant::now();
        // A large "part" must not block when limiting is off.
        limiter.acquire(64 * 1024 * 1024);
        assert!(start.elapsed() < Duration::from_millis(50));
    }

    #[test]
    fn limiter_caps_throughput() {
        // 10 MB/s cap; a 5 MB part needs ~0.5 s of credit.
        let bps = Arc::new(AtomicU64::new(10_000_000));
        let abort = Arc::new(AtomicBool::new(false));
        let limiter = BandwidthLimiter::new(bps.clone(), abort.clone());
        let start = Instant::now();
        limiter.acquire(5_000_000);
        let elapsed = start.elapsed();
        assert!(
            elapsed >= Duration::from_millis(300),
            "limiter should throttle, elapsed={elapsed:?}"
        );
        assert!(elapsed < Duration::from_secs(5));
        // Raising the cap to unlimited lets the next acquire through at once.
        bps.store(0, Ordering::Relaxed);
        let start = Instant::now();
        limiter.acquire(5_000_000);
        assert!(start.elapsed() < Duration::from_millis(50));
    }

    #[test]
    fn limiter_abort_interrupts_sleep() {
        // A very low rate would block for a very long time; abort must cut it
        // short so a cancelled transfer never stalls inside the limiter.
        let bps = Arc::new(AtomicU64::new(1_000));
        let abort = Arc::new(AtomicBool::new(false));
        let limiter = BandwidthLimiter::new(bps, abort.clone());
        abort.store(true, Ordering::Relaxed);
        let start = Instant::now();
        limiter.acquire(1_000_000);
        assert!(start.elapsed() < Duration::from_millis(100));
    }

    #[test]
    fn file_name_takes_last_component() {
        assert_eq!(file_name("a/b/c.txt"), "c.txt");
        assert_eq!(file_name("top.txt"), "top.txt");
        assert_eq!(file_name("win\\path\\file.bin"), "file.bin");
    }

    #[test]
    fn expected_part_len_matches_protocol() {
        // 10 MiB file => 3 parts: 4 MiB, 4 MiB, 2 MiB.
        let size = 10u64 * 1024 * 1024;
        let pc = size.div_ceil(PART_SIZE as u64);
        assert_eq!(pc, 3);
        assert_eq!(expected_part_len(size, pc, 0), PART_SIZE as u64);
        assert_eq!(expected_part_len(size, pc, 1), PART_SIZE as u64);
        assert_eq!(expected_part_len(size, pc, 2), size - 2 * PART_SIZE as u64);
        // Empty file has no parts.
        assert_eq!(expected_part_len(0, 0, 0), 0);
    }

    #[test]
    fn danger_gate_blocks_undisclosed_danger() {
        // Undisclosed executable content must block.
        assert!(must_block_undisclosed(
            0,
            0,
            liora_storage::FLAG_DANGEROUS_EXECUTABLE
        ));
        // Disclosed via sender flags => allowed (routed to Apps, not blocked).
        assert!(!must_block_undisclosed(
            0,
            liora_storage::FLAG_DANGEROUS_EXECUTABLE,
            liora_storage::FLAG_DANGEROUS_EXECUTABLE
        ));
        // Disclosed via receiver extension flags => allowed.
        assert!(!must_block_undisclosed(
            liora_storage::FLAG_DANGEROUS_SCRIPT,
            0,
            liora_storage::FLAG_DANGEROUS_SCRIPT
        ));
        // Benign content => allowed.
        assert!(!must_block_undisclosed(0, 0, 0));
        // Unknown declared bits count as disclosed danger (conservative).
        assert!(!must_block_undisclosed(
            0,
            1 << 20,
            liora_storage::FLAG_DANGEROUS_EXECUTABLE
        ));
    }
}
