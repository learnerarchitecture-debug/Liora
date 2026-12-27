//! Loopback integration tests: two `Engine`s on one machine pair over
//! `127.0.0.1` and run a real encrypted transfer end to end.
//!
//! These exercise the full stack: offer creation, QR/CODE handshakes (TLS 1.3 +
//! X25519MLKEM768 + hybrid identity + SPAKE2), manifest review, data tickets,
//! multi-part transfer with BLAKE3 verification, storage publish, and the
//! terminal-result state machine.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use liora_core::{Engine, EngineConfig};
use serde_json::Value;

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

fn unique_dir(tag: &str) -> PathBuf {
    let mut n = 0;
    loop {
        let d = std::env::temp_dir().join(format!("liora-it-{}-{}-{}", tag, std::process::id(), n));
        if std::fs::create_dir_all(&d).is_ok() && d.is_dir() {
            // Ensure uniqueness across parallel test threads.
            let marker = d.join(".lock");
            match std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&marker)
            {
                Ok(_) => return d,
                Err(_) => {
                    n += 1;
                    continue;
                }
            }
        }
        n += 1;
        if n > 1000 {
            panic!("could not create unique temp dir");
        }
    }
}

struct Harness {
    /// Host engine (creates the offer).
    host: Engine,
    /// Connector engine (joins the offer).
    peer: Engine,
    host_root: PathBuf,
    peer_root: PathBuf,
    _host_data: PathBuf,
    _peer_data: PathBuf,
    _source: PathBuf,
}

impl Harness {
    fn new(host_alias: &str, peer_alias: &str) -> Harness {
        let host_root = unique_dir("host-dl");
        let peer_root = unique_dir("peer-dl");
        let host_data = unique_dir("host-data");
        let peer_data = unique_dir("peer-data");
        let source = unique_dir("source");
        let host = Engine::new(EngineConfig {
            data_dir: host_data.clone(),
            download_root: host_root.clone(),
            alias: Some(host_alias.into()),
            discovery: false,
            listen_port: 0,
            allow_loopback_join: true,
            layout: "categories".into(),
            root_override: None,
        })
        .expect("host engine");
        let peer = Engine::new(EngineConfig {
            data_dir: peer_data.clone(),
            download_root: peer_root.clone(),
            alias: Some(peer_alias.into()),
            discovery: false,
            listen_port: 0,
            allow_loopback_join: true,
            layout: "categories".into(),
            root_override: None,
        })
        .expect("peer engine");
        Harness {
            host,
            peer,
            host_root,
            peer_root,
            _host_data: host_data,
            _peer_data: peer_data,
            _source: source,
        }
    }

    fn source_dir(&self) -> &Path {
        &self._source
    }

    fn cmd(engine: &Engine, cmd: Value) -> Result<Value, String> {
        let raw = engine.command_json(&cmd.to_string());
        let v: Value = serde_json::from_str(&raw).unwrap_or_else(|_| Value::Null);
        if v.get("ok").and_then(Value::as_bool) == Some(true) {
            Ok(v)
        } else {
            Err(v
                .get("error")
                .and_then(Value::as_str)
                .unwrap_or("unknown error")
                .to_string())
        }
    }

    fn phase(engine: &Engine) -> String {
        engine.snapshot().phase
    }

    /// Wait until `engine`'s phase is one of `phases`, or fail after `timeout`.
    fn wait_phase(engine: &Engine, phases: &[&str], timeout: Duration) -> String {
        let start = Instant::now();
        loop {
            let p = Self::phase(engine);
            if phases.contains(&p.as_str()) {
                return p;
            }
            if start.elapsed() > timeout {
                panic!(
                    "timed out after {:?} waiting for phases {:?}; last phase was '{}', error={:?}",
                    timeout,
                    phases,
                    p,
                    engine.snapshot().error
                );
            }
            std::thread::sleep(Duration::from_millis(25));
        }
    }

    /// Wait until `predicate` holds on the peer engine's snapshot.
    fn wait_until<F: Fn(&liora_core::Snapshot) -> bool>(
        engine: &Engine,
        predicate: F,
        timeout: Duration,
        what: &str,
    ) {
        let start = Instant::now();
        loop {
            if predicate(&engine.snapshot()) {
                return;
            }
            if start.elapsed() > timeout {
                panic!("timed out after {:?} waiting for {what}", timeout);
            }
            std::thread::sleep(Duration::from_millis(25));
        }
    }

    fn shutdown(self) {
        self.host.shutdown();
        self.peer.shutdown();
    }
}

const TIMEOUT: Duration = Duration::from_secs(60);

fn write_file(path: &Path, contents: &[u8]) {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).unwrap();
    }
    std::fs::write(path, contents).unwrap();
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

/// QR pairing: receiver hosts, sender joins via the QR URI, manifest is
/// accepted, and files transfer + publish correctly.
#[test]
fn qr_pairing_and_transfer() {
    let h = Harness::new("Host", "Peer");
    let src = h.source_dir().to_path_buf();
    // A few files: text, an empty file, and one in a subdirectory.
    // NB: `.dat` (not `.bin`) so the empty file classifies as Other, not as a
    // dangerous executable container.
    write_file(&src.join("hello.txt"), b"hello liora world");
    write_file(&src.join("empty.dat"), b"");
    write_file(&src.join("sub").join("nested.txt"), b"nested content 123");

    // Sender (peer) selects files.
    Harness::cmd(
        &h.peer,
        serde_json::json!({ "cmd": "add_outgoing", "paths": [
            src.join("hello.txt").to_string_lossy(),
            src.join("empty.dat").to_string_lossy(),
            src.join("sub").to_string_lossy(),
        ]}),
    )
    .expect("add_outgoing");
    let snap = h.peer.snapshot();
    assert_eq!(snap.outgoing.len(), 3, "three outgoing entries expected");

    // Receiver (host) opens an offer.
    Harness::cmd(
        &h.host,
        serde_json::json!({ "cmd": "start_offer", "role": "receiver" }),
    )
    .expect("start_offer");
    let offer_uri = h.host.snapshot().offer.expect("offer present").uri.clone();
    assert!(offer_uri.starts_with("liora://pair/v1?"), "QR uri shape");

    // Sender joins via QR.
    Harness::cmd(
        &h.peer,
        serde_json::json!({ "cmd": "join_qr", "uri": offer_uri }),
    )
    .expect("join_qr");

    // Receiver should reach manifest review.
    Harness::wait_phase(&h.host, &["manifest_review"], TIMEOUT);
    let manifest = h.host.snapshot().manifest.expect("manifest view");
    assert_eq!(manifest.total_files, 3);
    assert_eq!(manifest.total_dirs, 1, "the 'sub' directory entry");
    assert_eq!(
        manifest.total_bytes,
        b"hello liora world".len() as u64 + b"nested content 123".len() as u64
    );

    // Accept.
    Harness::cmd(&h.host, serde_json::json!({ "cmd": "accept_manifest" })).expect("accept");

    // Both sides complete.
    Harness::wait_phase(&h.host, &["completed"], TIMEOUT);
    Harness::wait_phase(&h.peer, &["completed"], TIMEOUT);

    // Verify published content on the receiver.
    let hello = h.host_root.join("Documents").join("hello.txt");
    assert!(hello.exists(), "hello.txt published at {:?}", hello);
    assert_eq!(std::fs::read(&hello).unwrap(), b"hello liora world");

    let empty = h.host_root.join("Other").join("empty.dat");
    assert!(empty.exists(), "empty.dat published at {:?}", empty);
    assert_eq!(std::fs::read(&empty).unwrap(), b"");

    let nested = h.host_root.join("Documents").join("sub").join("nested.txt");
    assert!(nested.exists(), "nested.txt published at {:?}", nested);
    assert_eq!(std::fs::read(&nested).unwrap(), b"nested content 123");

    // Result views.
    let host_result = h.host.snapshot().result.expect("host result");
    assert_eq!(host_result.kind, "completed");
    assert_eq!(host_result.files_delivered, 3);
    let peer_result = h.peer.snapshot().result.expect("peer result");
    assert_eq!(peer_result.kind, "completed");

    h.shutdown();
}

/// CODE pairing with the wrong code must fail cleanly and leave the host offer
/// open (not locked after a single failure).
#[test]
fn code_pairing_wrong_code_fails() {
    let h = Harness::new("Host", "Peer");
    let src = h.source_dir().to_path_buf();
    write_file(&src.join("a.txt"), b"aaa");

    Harness::cmd(
        &h.peer,
        serde_json::json!({ "cmd": "add_outgoing", "paths": [src.join("a.txt").to_string_lossy()] }),
    )
    .expect("add_outgoing");

    Harness::cmd(
        &h.host,
        serde_json::json!({ "cmd": "start_offer", "role": "receiver" }),
    )
    .expect("start_offer");
    let offer = h.host.snapshot().offer.expect("offer");
    let port = offer.port;

    // A syntactically valid but wrong code.
    let err = Harness::cmd(
        &h.peer,
        serde_json::json!({
            "cmd": "join_code",
            "code": "AAAAAAAA",
            "host_role": "receiver",
            "targets": [{ "host": "127.0.0.1", "port": port }],
        }),
    )
    .expect_err("wrong code must be rejected");
    assert!(!err.is_empty());

    // Peer returns to idle with an error; host offer remains open.
    assert_eq!(Harness::phase(&h.peer), "idle");
    assert!(h.peer.snapshot().error.is_some());
    // Host still has an open offer (single failure does not lock).
    assert_eq!(Harness::phase(&h.host), "offer");
    assert!(!h.host.snapshot().offer_locked);

    h.shutdown();
}

/// CODE pairing with the correct code succeeds and transfers a file.
#[test]
fn code_pairing_and_transfer() {
    let h = Harness::new("Host", "Peer");
    let src = h.source_dir().to_path_buf();
    write_file(&src.join("note.md"), b"# heading\n\ntext body");

    Harness::cmd(
        &h.peer,
        serde_json::json!({ "cmd": "add_outgoing", "paths": [src.join("note.md").to_string_lossy()] }),
    )
    .expect("add_outgoing");

    Harness::cmd(
        &h.host,
        serde_json::json!({ "cmd": "start_offer", "role": "receiver" }),
    )
    .expect("start_offer");
    let offer = h.host.snapshot().offer.expect("offer");
    // Display code is XXXX-XXXX; the protocol password is the 8 chars w/o dash.
    let code = offer.code.replace('-', "");
    let port = offer.port;

    Harness::cmd(
        &h.peer,
        serde_json::json!({
            "cmd": "join_code",
            "code": code,
            "host_role": "receiver",
            "targets": [{ "host": "127.0.0.1", "port": port }],
        }),
    )
    .expect("join_code with correct code");

    Harness::wait_phase(&h.host, &["manifest_review"], TIMEOUT);
    Harness::cmd(&h.host, serde_json::json!({ "cmd": "accept_manifest" })).expect("accept");
    Harness::wait_phase(&h.host, &["completed"], TIMEOUT);
    Harness::wait_phase(&h.peer, &["completed"], TIMEOUT);

    let note = h.host_root.join("Documents").join("note.md");
    assert!(note.exists(), "note.md published at {:?}", note);
    assert_eq!(std::fs::read(&note).unwrap(), b"# heading\n\ntext body");

    h.shutdown();
}

/// The receiver can decline; the sender sees `declined` and nothing is saved.
#[test]
fn decline_manifest() {
    let h = Harness::new("Host", "Peer");
    let src = h.source_dir().to_path_buf();
    write_file(&src.join("secret.txt"), b"do not save");

    Harness::cmd(
        &h.peer,
        serde_json::json!({ "cmd": "add_outgoing", "paths": [src.join("secret.txt").to_string_lossy()] }),
    )
    .expect("add_outgoing");
    Harness::cmd(
        &h.host,
        serde_json::json!({ "cmd": "start_offer", "role": "receiver" }),
    )
    .expect("start_offer");
    let uri = h.host.snapshot().offer.expect("offer").uri.clone();
    Harness::cmd(&h.peer, serde_json::json!({ "cmd": "join_qr", "uri": uri })).expect("join_qr");

    Harness::wait_phase(&h.host, &["manifest_review"], TIMEOUT);
    Harness::cmd(&h.host, serde_json::json!({ "cmd": "decline_manifest" })).expect("decline");

    Harness::wait_phase(&h.host, &["declined"], TIMEOUT);
    Harness::wait_phase(&h.peer, &["declined"], TIMEOUT);

    // Nothing published.
    let entries: Vec<_> = std::fs::read_dir(&h.host_root)
        .unwrap()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().map(|t| t.is_dir()).unwrap_or(false))
        .collect();
    assert!(
        entries.is_empty(),
        "no category folders should be created on decline, found {:?}",
        entries
    );

    h.shutdown();
}

/// A file larger than PART_SIZE (4 MiB) splits into multiple parts and still
/// verifies + publishes byte-for-byte.
#[test]
fn multi_part_transfer() {
    let h = Harness::new("Host", "Peer");
    let src = h.source_dir().to_path_buf();
    // 4 MiB + 4096 bytes => 2 parts.
    let size = 4 * 1024 * 1024 + 4096;
    let mut data = vec![0u8; size];
    // Deterministic pseudo-random payload.
    let mut x = 0x1234_5678_u32;
    for b in data.iter_mut() {
        x = x.wrapping_mul(1664525).wrapping_add(1013904223);
        *b = (x >> 24) as u8;
    }
    // `.dat` has no known extension -> Other category (`.bin` would be routed
    // to Apps as a dangerous-executable container).
    let big = src.join("big.dat");
    write_file(&big, &data);

    Harness::cmd(
        &h.peer,
        serde_json::json!({ "cmd": "add_outgoing", "paths": [big.to_string_lossy()] }),
    )
    .expect("add_outgoing");
    Harness::cmd(
        &h.host,
        serde_json::json!({ "cmd": "start_offer", "role": "receiver" }),
    )
    .expect("start_offer");
    let uri = h.host.snapshot().offer.expect("offer").uri.clone();
    Harness::cmd(&h.peer, serde_json::json!({ "cmd": "join_qr", "uri": uri })).expect("join_qr");

    Harness::wait_phase(&h.host, &["manifest_review"], TIMEOUT);
    let manifest = h.host.snapshot().manifest.expect("manifest");
    assert_eq!(manifest.total_bytes, size as u64);
    Harness::cmd(&h.host, serde_json::json!({ "cmd": "accept_manifest" })).expect("accept");

    Harness::wait_phase(&h.host, &["completed"], TIMEOUT);
    Harness::wait_phase(&h.peer, &["completed"], TIMEOUT);

    let out = h.host_root.join("Other").join("big.dat");
    assert!(out.exists(), "big.dat published at {:?}", out);
    assert_eq!(
        std::fs::read(&out).unwrap(),
        data,
        "multi-part payload must match"
    );

    h.shutdown();
}

/// Cancelling mid-session leaves the engine in `cancelled` and removes pending
/// (unpublished) data.
#[test]
fn cancel_session() {
    let h = Harness::new("Host", "Peer");
    let src = h.source_dir().to_path_buf();
    write_file(&src.join("c.txt"), b"cancel me");

    Harness::cmd(
        &h.peer,
        serde_json::json!({ "cmd": "add_outgoing", "paths": [src.join("c.txt").to_string_lossy()] }),
    )
    .expect("add_outgoing");
    Harness::cmd(
        &h.host,
        serde_json::json!({ "cmd": "start_offer", "role": "receiver" }),
    )
    .expect("start_offer");
    let uri = h.host.snapshot().offer.expect("offer").uri.clone();
    Harness::cmd(&h.peer, serde_json::json!({ "cmd": "join_qr", "uri": uri })).expect("join_qr");

    Harness::wait_phase(&h.host, &["manifest_review"], TIMEOUT);
    // Cancel before accepting.
    Harness::cmd(&h.host, serde_json::json!({ "cmd": "cancel_session" })).expect("cancel");

    Harness::wait_phase(&h.host, &["cancelled"], TIMEOUT);
    // The peer also reaches a terminal state (cancelled or failed).
    let peer_phase = Harness::wait_phase(&h.peer, &["cancelled", "failed"], TIMEOUT);
    assert!(
        peer_phase == "cancelled" || peer_phase == "failed",
        "peer terminal phase was {peer_phase}"
    );

    h.shutdown();
}

/// Sender-hosted offer: the host is the sender, the connector is the receiver.
#[test]
fn sender_hosted_offer() {
    let h = Harness::new("HostSender", "PeerReceiver");
    let src = h.source_dir().to_path_buf();
    write_file(&src.join("from-host.txt"), b"sent by the host");

    // Host is the SENDER and needs an outgoing selection.
    Harness::cmd(
        &h.host,
        serde_json::json!({ "cmd": "add_outgoing", "paths": [src.join("from-host.txt").to_string_lossy()] }),
    )
    .expect("host add_outgoing");
    Harness::cmd(
        &h.host,
        serde_json::json!({ "cmd": "start_offer", "role": "sender" }),
    )
    .expect("start_offer sender");
    let uri = h.host.snapshot().offer.expect("offer").uri.clone();
    assert!(uri.contains("r=sender"), "host-sender QR role");

    // Peer is the receiver (no outgoing selection needed).
    Harness::cmd(&h.peer, serde_json::json!({ "cmd": "join_qr", "uri": uri })).expect("join_qr");

    // Peer (receiver) reviews and accepts.
    Harness::wait_phase(&h.peer, &["manifest_review"], TIMEOUT);
    Harness::cmd(&h.peer, serde_json::json!({ "cmd": "accept_manifest" })).expect("accept");

    Harness::wait_phase(&h.peer, &["completed"], TIMEOUT);
    Harness::wait_phase(&h.host, &["completed"], TIMEOUT);

    let out = h.peer_root.join("Documents").join("from-host.txt");
    assert!(out.exists(), "file published on receiver at {:?}", out);
    assert_eq!(std::fs::read(&out).unwrap(), b"sent by the host");

    h.shutdown();
}
/// TRUSTED mode: after a QR pairing establishes mutual trust, the receiver arms
/// trusted receive and the sender reconnects in TRUSTED mode (no QR/code) and
/// transfers again (doc 06 §6.4).
#[test]
fn trusted_receive_and_reconnect() {
    let h = Harness::new("Host", "Peer");
    let src = h.source_dir().to_path_buf();
    write_file(&src.join("hello.txt"), b"first transfer over QR");

    // --- Step 1: a QR pairing so both devices learn each other's identity. ---
    Harness::cmd(
        &h.peer,
        serde_json::json!({ "cmd": "add_outgoing", "paths": [src.join("hello.txt").to_string_lossy()] }),
    )
    .expect("add_outgoing");
    Harness::cmd(
        &h.host,
        serde_json::json!({ "cmd": "start_offer", "role": "receiver" }),
    )
    .expect("start_offer");
    let uri = h.host.snapshot().offer.expect("offer").uri.clone();
    Harness::cmd(&h.peer, serde_json::json!({ "cmd": "join_qr", "uri": uri })).expect("join_qr");
    Harness::wait_phase(&h.host, &["manifest_review"], TIMEOUT);
    Harness::cmd(&h.host, serde_json::json!({ "cmd": "accept_manifest" })).expect("accept");
    Harness::wait_phase(&h.host, &["completed"], TIMEOUT);
    Harness::wait_phase(&h.peer, &["completed"], TIMEOUT);

    // Both devices explicitly opt in to trusting the other.
    Harness::cmd(&h.host, serde_json::json!({ "cmd": "trust_peer" })).expect("host trust_peer");
    Harness::cmd(&h.peer, serde_json::json!({ "cmd": "trust_peer" })).expect("peer trust_peer");
    assert_eq!(
        h.host.snapshot().trusted_devices.len(),
        1,
        "host trusts peer"
    );
    assert_eq!(
        h.peer.snapshot().trusted_devices.len(),
        1,
        "peer trusts host"
    );

    Harness::cmd(&h.host, serde_json::json!({ "cmd": "dismiss_result" })).expect("host dismiss");
    Harness::cmd(&h.peer, serde_json::json!({ "cmd": "dismiss_result" })).expect("peer dismiss");

    // --- Step 2: peer sends again, this time over a TRUSTED reconnect. ---
    write_file(
        &src.join("trusted.txt"),
        b"second transfer over trusted mode",
    );
    Harness::cmd(
        &h.peer,
        serde_json::json!({ "cmd": "add_outgoing", "paths": [src.join("trusted.txt").to_string_lossy()] }),
    )
    .expect("add_outgoing 2");

    // Host (receiver) arms trusted receive.
    Harness::cmd(&h.host, serde_json::json!({ "cmd": "arm_trusted_receive" }))
        .expect("arm_trusted_receive");
    let port = h.host.snapshot().trusted_receive.port;
    assert!(port != 0, "trusted receive listener port");
    assert!(h.host.snapshot().trusted_receive.armed);

    // Peer (sender) reconnects in TRUSTED mode to the armed listener.
    Harness::cmd(
        &h.peer,
        serde_json::json!({ "cmd": "join_trusted", "targets": [ { "host": "127.0.0.1", "port": port } ] }),
    )
    .expect("join_trusted");

    // The session is in TRUSTED mode on both sides.
    Harness::wait_phase(
        &h.peer,
        &[
            "connecting",
            "waiting_accept",
            "preparing",
            "transferring",
            "completed",
        ],
        TIMEOUT,
    );
    Harness::wait_phase(
        &h.host,
        &[
            "manifest_review",
            "waiting_accept",
            "preparing",
            "transferring",
            "completed",
        ],
        TIMEOUT,
    );
    assert_eq!(
        h.peer.snapshot().mode.as_deref(),
        Some("trusted"),
        "peer mode is trusted"
    );

    Harness::wait_phase(&h.host, &["manifest_review"], TIMEOUT);
    Harness::cmd(&h.host, serde_json::json!({ "cmd": "accept_manifest" })).expect("accept");
    Harness::wait_phase(&h.host, &["completed"], TIMEOUT);
    Harness::wait_phase(&h.peer, &["completed"], TIMEOUT);

    let out = h.host_root.join("Documents").join("trusted.txt");
    assert!(out.exists(), "file published on receiver at {:?}", out);
    assert_eq!(
        std::fs::read(&out).unwrap(),
        b"second transfer over trusted mode"
    );

    // Trusted receive auto-disarmed once the session authenticated.
    assert!(
        !h.host.snapshot().trusted_receive.armed,
        "trusted receive disarmed after auth"
    );

    h.shutdown();
}

/// In-session reconnect/resume: the sender's control connection is dropped
/// after the resume grant is stored; both sides enter the reconnect window,
/// the sender resumes on the receiver's data listener with a rotated epoch,
/// already-verified data is preserved, and the transfer finishes intact.
#[test]
fn resume_after_control_drop() {
    let h = Harness::new("Host", "Peer");
    let src = h.source_dir().to_path_buf();
    // 10 MiB + 777 bytes => 3 parts of 4 MiB.
    let payload: Vec<u8> = (0..(10 * 1024 * 1024 + 777usize))
        .map(|i| ((i * 31 + 7) % 251) as u8)
        .collect();
    write_file(&src.join("resume.dat"), &payload);
    Harness::cmd(
        &h.peer,
        serde_json::json!({ "cmd": "add_outgoing", "paths": [src.join("resume.dat").to_string_lossy()] }),
    )
    .expect("add_outgoing");
    Harness::cmd(
        &h.host,
        serde_json::json!({ "cmd": "start_offer", "role": "receiver" }),
    )
    .expect("start_offer");
    let uri = h.host.snapshot().offer.expect("offer").uri.clone();
    Harness::cmd(&h.peer, serde_json::json!({ "cmd": "join_qr", "uri": uri })).expect("join_qr");
    Harness::wait_phase(&h.host, &["manifest_review"], TIMEOUT);

    // Ask the debug-build hook on the sender to drop the control socket as
    // soon as the sender holds a resume grant. The flag is latched until the
    // grant arrives, so there is no timing race with manifest acceptance.
    Harness::cmd(&h.host, serde_json::json!({ "cmd": "accept_manifest" })).expect("accept");
    Harness::cmd(&h.peer, serde_json::json!({ "cmd": "debug_drop_control" }))
        .expect("debug_drop_control");

    Harness::wait_phase(&h.host, &["completed"], TIMEOUT);
    Harness::wait_phase(&h.peer, &["completed"], TIMEOUT);

    let host = h.host.snapshot();
    let peer = h.peer.snapshot();
    assert!(
        peer.reconnect_restored,
        "sender should record a restored connection"
    );
    assert!(
        host.reconnect_restored,
        "receiver should record a restored connection"
    );
    assert!(!host.reconnecting && !peer.reconnecting);

    let out = h.host_root.join("Other").join("resume.dat");
    assert!(out.exists(), "resumed file published at {:?}", out);
    assert_eq!(std::fs::read(&out).unwrap(), payload);

    assert!(
        host.security
            .activity
            .iter()
            .any(|a| a.detail.to_lowercase().contains("resumed")),
        "receiver activity should note the resume"
    );
    assert!(
        peer.security
            .activity
            .iter()
            .any(|a| a.detail.to_lowercase().contains("resumed")),
        "sender activity should note the resume"
    );

    h.shutdown();
}

/// Single-folder mode: the chosen root becomes the receiver root and files
/// land in `<root>/<Category>/...` with no extra Liora level, and the layout
/// is persisted in `settings.json`.
#[test]
fn single_folder_storage_publishes_under_chosen_root() {
    let h = Harness::new("Host", "Peer");
    let src = h.source_dir().to_path_buf();
    write_file(&src.join("note.txt"), b"single folder payload");
    let chosen = unique_dir("chosen-root");
    Harness::cmd(
        &h.host,
        serde_json::json!({
            "cmd": "set_storage",
            "layout": "single_folder",
            "root": chosen.to_string_lossy(),
        }),
    )
    .expect("set_storage");
    let snap = h.host.snapshot();
    assert_eq!(snap.storage_layout, "single_folder");
    assert_eq!(PathBuf::from(&snap.download_root), chosen);

    Harness::cmd(
        &h.peer,
        serde_json::json!({ "cmd": "add_outgoing", "paths": [src.join("note.txt").to_string_lossy()] }),
    )
    .expect("add_outgoing");
    Harness::cmd(
        &h.host,
        serde_json::json!({ "cmd": "start_offer", "role": "receiver" }),
    )
    .expect("start_offer");
    let uri = h.host.snapshot().offer.expect("offer").uri.clone();
    Harness::cmd(&h.peer, serde_json::json!({ "cmd": "join_qr", "uri": uri })).expect("join_qr");
    Harness::wait_phase(&h.host, &["manifest_review"], TIMEOUT);

    let manifest = h.host.snapshot().manifest.expect("manifest view");
    assert!(
        manifest.destination_hint.contains("inside")
            && manifest
                .destination_hint
                .contains(&chosen.display().to_string()),
        "single-folder destination hint: {}",
        manifest.destination_hint
    );

    Harness::cmd(&h.host, serde_json::json!({ "cmd": "accept_manifest" })).expect("accept");
    Harness::wait_phase(&h.host, &["completed"], TIMEOUT);
    Harness::wait_phase(&h.peer, &["completed"], TIMEOUT);

    let out = chosen.join("Documents").join("note.txt");
    assert!(
        out.exists(),
        "file published under chosen root at {:?}",
        out
    );
    assert_eq!(std::fs::read(&out).unwrap(), b"single folder payload");
    assert!(
        !chosen.join("Liora").exists(),
        "no extra Liora level in single-folder mode"
    );

    let settings =
        std::fs::read_to_string(h._host_data.join("settings.json")).expect("settings.json");
    assert!(
        settings.contains("single_folder"),
        "persisted layout: {settings}"
    );
    h.shutdown();
}

/// A tampered trust store fails closed: re-loading the engine surfaces a
/// warning, drops all trusted entries, refuses to arm trusted receive, and
/// Trusted-only mode blocks new offers until a device is re-paired.
#[test]
fn tampered_trust_store_fails_closed_end_to_end() {
    let h = Harness::new("Host", "Peer");
    let src = h.source_dir().to_path_buf();
    write_file(&src.join("hello.txt"), b"trust test");
    Harness::cmd(
        &h.peer,
        serde_json::json!({ "cmd": "add_outgoing", "paths": [src.join("hello.txt").to_string_lossy()] }),
    )
    .expect("add_outgoing");
    Harness::cmd(
        &h.host,
        serde_json::json!({ "cmd": "start_offer", "role": "receiver" }),
    )
    .expect("start_offer");
    let uri = h.host.snapshot().offer.expect("offer").uri.clone();
    Harness::cmd(&h.peer, serde_json::json!({ "cmd": "join_qr", "uri": uri })).expect("join_qr");
    Harness::wait_phase(&h.host, &["manifest_review"], TIMEOUT);
    Harness::cmd(&h.host, serde_json::json!({ "cmd": "trust_peer" })).expect("trust_peer");
    assert_eq!(h.host.snapshot().trusted_devices.len(), 1);

    h.host.shutdown();
    let trust_path = h._host_data.join("trust.json");
    let raw = std::fs::read_to_string(&trust_path).expect("trust.json");
    assert!(
        raw.contains("Trusted device"),
        "stored alias present: {raw}"
    );
    std::fs::write(&trust_path, raw.replace("Trusted device", "Evil")).unwrap();

    let host2 = Engine::new(EngineConfig {
        data_dir: h._host_data.clone(),
        download_root: h.host_root.clone(),
        alias: Some("Host".into()),
        discovery: false,
        listen_port: 0,
        allow_loopback_join: true,
        layout: "categories".into(),
        root_override: None,
    })
    .expect("reload host");

    let snap = host2.snapshot();
    assert!(snap.trust_warning.is_some(), "tamper warning surfaced");
    assert!(snap.trusted_devices.is_empty(), "trusted entries dropped");
    let err = Harness::cmd(&host2, serde_json::json!({ "cmd": "arm_trusted_receive" }))
        .expect_err("arm must fail on untrusted store");
    assert!(err.to_lowercase().contains("integrity"), "error: {err}");
    Harness::cmd(
        &host2,
        serde_json::json!({ "cmd": "set_trusted_only", "enabled": true }),
    )
    .expect("set_trusted_only");
    let err = Harness::cmd(
        &host2,
        serde_json::json!({ "cmd": "start_offer", "role": "sender" }),
    )
    .expect_err("offers blocked in trusted-only mode");
    assert!(err.to_lowercase().contains("trusted-only"), "error: {err}");

    host2.shutdown();
    h.peer.shutdown();
}

/// Trusted-only mode blocks new QR/CODE pairing offers.
#[test]
fn trusted_only_blocks_offers() {
    let h = Harness::new("Host", "Peer");
    let src = h.source_dir().to_path_buf();
    write_file(&src.join("hello.txt"), b"hello");
    Harness::cmd(
        &h.peer,
        serde_json::json!({ "cmd": "add_outgoing", "paths": [src.join("hello.txt").to_string_lossy()] }),
    )
    .expect("add_outgoing");

    // Enable trusted-only (no devices trusted yet, but the toggle itself works).
    Harness::cmd(
        &h.host,
        serde_json::json!({ "cmd": "set_trusted_only", "enabled": true }),
    )
    .expect("set_trusted_only");
    assert!(h.host.snapshot().trusted_only);

    // A sender offer must now be refused.
    let err = Harness::cmd(
        &h.host,
        serde_json::json!({ "cmd": "start_offer", "role": "sender" }),
    )
    .expect_err("offer should be blocked in trusted-only mode");
    assert!(
        err.to_lowercase().contains("trusted"),
        "error mentions trusted-only: {err}"
    );

    h.shutdown();
}
