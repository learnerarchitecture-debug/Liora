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
        let d = std::env::temp_dir().join(format!(
            "liora-it-{}-{}-{}",
            tag,
            std::process::id(),
            n
        ));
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
        })
        .expect("host engine");
        let peer = Engine::new(EngineConfig {
            data_dir: peer_data.clone(),
            download_root: peer_root.clone(),
            alias: Some(peer_alias.into()),
            discovery: false,
            listen_port: 0,
            allow_loopback_join: true,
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
    Harness::cmd(&h.host, serde_json::json!({ "cmd": "start_offer", "role": "receiver" }))
        .expect("start_offer");
    let offer_uri = h
        .host
        .snapshot()
        .offer
        .expect("offer present")
        .uri
        .clone();
    assert!(offer_uri.starts_with("liora://pair/v1?"), "QR uri shape");

    // Sender joins via QR.
    Harness::cmd(&h.peer, serde_json::json!({ "cmd": "join_qr", "uri": offer_uri }))
        .expect("join_qr");

    // Receiver should reach manifest review.
    Harness::wait_phase(&h.host, &["manifest_review"], TIMEOUT);
    let manifest = h.host.snapshot().manifest.expect("manifest view");
    assert_eq!(manifest.total_files, 3);
    assert_eq!(manifest.total_dirs, 1, "the 'sub' directory entry");
    assert_eq!(manifest.total_bytes, b"hello liora world".len() as u64 + b"nested content 123".len() as u64);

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

    Harness::cmd(&h.host, serde_json::json!({ "cmd": "start_offer", "role": "receiver" }))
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

    Harness::cmd(&h.host, serde_json::json!({ "cmd": "start_offer", "role": "receiver" }))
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
    Harness::cmd(&h.host, serde_json::json!({ "cmd": "start_offer", "role": "receiver" }))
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
    Harness::cmd(&h.host, serde_json::json!({ "cmd": "start_offer", "role": "receiver" }))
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
    assert_eq!(std::fs::read(&out).unwrap(), data, "multi-part payload must match");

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
    Harness::cmd(&h.host, serde_json::json!({ "cmd": "start_offer", "role": "receiver" }))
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
    Harness::cmd(&h.host, serde_json::json!({ "cmd": "start_offer", "role": "sender" }))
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