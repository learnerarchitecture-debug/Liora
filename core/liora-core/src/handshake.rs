//! Pairing handshakes: host (offer owner) and connector (QR / CODE).

use std::fmt;
use std::io::Write;
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use liora_crypto::code as codec;
use liora_crypto::pake::{PakeInitiator, PakeResponder};
use liora_crypto::qr::PairUri;
use liora_crypto::tls::{self, TlsCert};
use liora_crypto::transcript::{
    self, Transcript, identity_auth_message, pake_confirm_connector, pake_confirm_host,
    qr_client_confirm, qr_host_confirm, verification_phrase,
};
use liora_crypto::{
    ALPN_CTRL, EXPORTER_CONTEXT_BIND_PREFIX, EXPORTER_LABEL_BIND, MODE_CODE, MODE_QR, MODE_TRUSTED,
    ROLE_HOST_RECEIVER, ROLE_HOST_SENDER,
};
use liora_proto::framing::{PROTOCOL_VERSION, parse_envelope, read_control_envelope};
use liora_proto::msg;
use rustls::ServerConfig;
use std::sync::Arc;
use zeroize::Zeroize;

use crate::identity::DeviceIdentity;
use crate::tlsconn::{TlsConn, ct_eq};
use crate::trust::TrustLookup;

/// Debug trace, enabled with the `LIORA_DEBUG` environment variable.
macro_rules! hsdbg {
    ($($arg:tt)*) => {
        if std::env::var_os("LIORA_DEBUG").is_some() {
            eprintln!("[liora-hs] {}", format!($($arg)*));
        }
    };
}

/// Capability bit: peer implements in-session reconnect/resume.
pub const CAP_RESUME: u32 = 0x0000_0001;
/// Capability bit: peer supports trusted-device reconnect (doc 06 §1.2).
pub const CAP_TRUSTED_RECONNECT: u32 = 0x0000_0002;

/// Group capabilities advertised by this v1 build.
pub const LOCAL_CAPS: u32 = CAP_RESUME | CAP_TRUSTED_RECONNECT;

/// A live pairing offer held in the host's offer slot.
pub struct Offer {
    /// Offer ID (16 random bytes).
    pub id: [u8; 16],
    /// Host role value (`ROLE_HOST_RECEIVER` / `ROLE_HOST_SENDER`).
    pub role: u8,
    /// Manual code, 8 Crockford Base32 characters (zeroized on drop).
    pub code: [u8; 8],
    /// One-time QR secret (zeroized on drop).
    pub secret: [u8; 32],
    /// Ephemeral TLS certificate/key for this offer.
    pub cert: TlsCert,
    /// TLS server config (control ALPN).
    pub server_cfg: Arc<ServerConfig>,
    /// Monotonic expiry deadline.
    pub expires: Instant,
    /// Control listener port.
    pub port: u16,
}

impl Drop for Offer {
    fn drop(&mut self) {
        self.secret.zeroize();
        self.code.zeroize();
    }
}

/// The single host offer slot plus failure counter and lock flag.
#[derive(Default)]
pub struct OfferSlot {
    /// Currently open offer.
    pub offer: Option<Offer>,
    /// Failed confirmations against the current/last offer.
    pub failures: u32,
    /// True after five failed attempts; cleared when a new offer is created.
    pub locked: bool,
}

impl OfferSlot {
    /// The open, unexpired offer.
    pub fn open(&self) -> Option<&Offer> {
        self.offer.as_ref().filter(|o| Instant::now() < o.expires)
    }
}

/// Result of an authenticated pairing handshake.
pub struct SessionInfo {
    /// Authenticated TLS control stream.
    pub tls: TlsConn,
    /// Next outgoing sequence number.
    pub seq_tx: u32,
    /// Next expected incoming sequence number.
    pub seq_rx: u32,
    /// Pairing mode byte.
    pub mode: u8,
    /// Offer role byte.
    pub offer_role: u8,
    /// Session ID.
    pub session_id: [u8; 16],
    /// Verification phrase.
    pub phrase: String,
    /// Transcript hash `T`.
    pub t: [u8; 32],
    /// Pairing exporter.
    pub exporter: [u8; 32],
    /// Peer's hybrid public identity.
    pub peer_identity: liora_crypto::identity::IdentityPublic,
    /// Peer alias, when known out-of-band.
    pub peer_alias: Option<String>,
    /// True when the local device is the sender.
    pub is_sender: bool,
    /// Capabilities advertised by the peer during the handshake.
    pub peer_caps: u32,
}

/// Connector-side failure classes (doc 06 Â§6.3).
#[derive(Debug, Clone)]
pub enum JoinError {
    /// No TCP/TLS connection could be established to any endpoint.
    Unreachable,
    /// Uniform pre-auth failure (wrong code, expired, claimed, lock, race).
    Refused,
    /// Peer's protocol version is not supported.
    VersionUnsupported,
    /// Local validation failure.
    Local(String),
}

impl fmt::Display for JoinError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            JoinError::Unreachable => write!(f, "couldn't reach that device"),
            JoinError::Refused => write!(f, "code didn't work or is no longer valid"),
            JoinError::VersionUnsupported => write!(f, "the other device needs a Liora update"),
            JoinError::Local(s) => write!(f, "{s}"),
        }
    }
}

impl From<String> for JoinError {
    fn from(s: String) -> Self {
        JoinError::Local(s)
    }
}

#[derive(Debug)]
enum HsError {
    Timeout,
    VersionUnsupported,
    Protocol(String),
}

impl From<HsError> for String {
    fn from(e: HsError) -> Self {
        match e {
            HsError::Timeout => "handshake timed out".into(),
            HsError::VersionUnsupported => "version unsupported".into(),
            HsError::Protocol(s) => s,
        }
    }
}

struct HsChannel {
    tls: TlsConn,
    seq_tx: u32,
    seq_rx: u32,
}

impl HsChannel {
    fn new(tls: TlsConn) -> Self {
        HsChannel {
            tls,
            seq_tx: 0,
            seq_rx: 0,
        }
    }

    fn send(&mut self, body: msg::envelope::Body) -> Result<(), String> {
        let env = msg::Envelope {
            protocol_version: PROTOCOL_VERSION,
            epoch: 0,
            seq: self.seq_tx,
            body: Some(body),
        };
        let frame = liora_proto::framing::encode_envelope(&env)
            .map_err(|e| format!("encode handshake: {e}"))?;
        self.tls
            .write_all(&frame)
            .map_err(|e| format!("handshake write: {e}"))?;
        self.tls
            .flush()
            .map_err(|e| format!("handshake flush: {e}"))?;
        self.seq_tx = self.seq_tx.wrapping_add(1);
        Ok(())
    }

    fn recv(&mut self, timeout_ms: u64) -> Result<msg::envelope::Body, HsError> {
        self.tls
            .set_read_timeout(Some(Duration::from_millis(timeout_ms)));
        let raw = read_control_envelope(&mut self.tls).map_err(|e| match e {
            liora_proto::ProtoError::Io(io) => {
                hsdbg!("  control io error: kind={:?} msg={io}", io.kind());
                HsError::Timeout
            }
            other => HsError::Protocol(format!("handshake frame: {other}")),
        })?;
        let env = parse_envelope(&raw).map_err(|e| match e {
            liora_proto::ProtoError::VersionUnsupported(_) => HsError::VersionUnsupported,
            other => HsError::Protocol(format!("handshake envelope: {other}")),
        })?;
        if env.epoch != 0 || env.seq != self.seq_rx {
            return Err(HsError::Protocol("handshake sequence error".into()));
        }
        self.seq_rx = self.seq_rx.wrapping_add(1);
        env.body
            .ok_or_else(|| HsError::Protocol("handshake envelope without body".into()))
    }
}

fn identity_to_msg(p: &liora_crypto::identity::IdentityPublic) -> msg::IdentityPublicKey {
    msg::IdentityPublicKey {
        suite: liora_crypto::SUITE_IDENTITY_HYBRID,
        ed25519_pub: p.ed25519_pub.to_vec(),
        mldsa65_pub: p.mldsa65_pub.to_vec(),
    }
}

fn identity_from_msg(
    m: &Option<msg::IdentityPublicKey>,
) -> Result<liora_crypto::identity::IdentityPublic, String> {
    let m = m.as_ref().ok_or_else(|| "missing identity".to_string())?;
    if m.suite != liora_crypto::SUITE_IDENTITY_HYBRID {
        return Err("unsupported identity suite".into());
    }
    liora_crypto::identity::IdentityPublic::from_parts(&m.ed25519_pub, &m.mldsa65_pub)
        .map_err(|e| format!("invalid identity: {e}"))
}

fn fixed32(bytes: &[u8], what: &str) -> Result<[u8; 32], String> {
    if bytes.len() != 32 {
        return Err(format!("bad {what} length"));
    }
    let mut out = [0u8; 32];
    out.copy_from_slice(bytes);
    Ok(out)
}

fn fixed16(bytes: &[u8], what: &str) -> Result<[u8; 16], String> {
    if bytes.len() != 16 {
        return Err(format!("bad {what} length"));
    }
    let mut out = [0u8; 16];
    out.copy_from_slice(bytes);
    Ok(out)
}

fn bind_context(offer_id: &[u8; 16]) -> Vec<u8> {
    let mut ctx = Vec::with_capacity(EXPORTER_CONTEXT_BIND_PREFIX.len() + 16);
    ctx.extend_from_slice(EXPORTER_CONTEXT_BIND_PREFIX);
    ctx.extend_from_slice(offer_id);
    ctx
}

fn random_offer_id() -> [u8; 16] {
    liora_crypto::rng::bytes::<16>().unwrap_or([0x5A; 16])
}

fn random_code_string() -> String {
    match codec::generate() {
        Ok(c) => String::from_utf8_lossy(&c).into_owned(),
        Err(_) => "00000000".to_string(),
    }
}

fn random_nonce() -> [u8; 32] {
    liora_crypto::rng::bytes::<32>().unwrap_or([0x33; 32])
}

/// Derive session id and verification phrase from exporter + transcript hash.
fn derive_session(exporter: &[u8; 32], t: &[u8; 32]) -> ([u8; 16], String) {
    let sid = transcript::session_id(exporter, t);
    let pb = transcript::phrase_bytes(exporter, t);
    (sid, verification_phrase(&pb))
}

// ---------------------------------------------------------------------------
// Host handshake
// ---------------------------------------------------------------------------

/// Run the host side of a pairing handshake on a freshly accepted TLS stream.
///
/// `cert_hash` is the SHA-256 SPKI hash of the host's offer certificate.
pub fn host_handshake(
    tls: TlsConn,
    local: &DeviceIdentity,
    cert_hash: [u8; 32],
    slot: &Mutex<OfferSlot>,
) -> Result<SessionInfo, String> {
    let mut ch = HsChannel::new(tls);
    let hello = match ch.recv(3000) {
        Ok(msg::envelope::Body::PairHello(h)) => h,
        Ok(other) => {
            hsdbg!("host: expected PairHello, got {other:?}");
            return Err("expected PairHello".into());
        }
        Err(e) => {
            hsdbg!("host: recv PairHello error: {e:?}");
            return Err(e.into());
        }
    };
    hsdbg!(
        "host: PairHello mode={} offer_id_len={} caps={}",
        hello.mode,
        hello.offer_id.len(),
        hello.capabilities
    );
    let mode = hello.mode as u8;
    if mode != MODE_QR && mode != MODE_CODE {
        if mode == liora_crypto::MODE_TRUSTED {
            let _ = ch.send(msg::envelope::Body::PairFailed(msg::PairFailed { code: 1 }));
        }
        return Err("unsupported pairing mode".into());
    }
    let client_caps = hello.capabilities;
    let client_nonce = fixed32(&hello.client_nonce, "client nonce")?;
    let client_identity = identity_from_msg(&hello.client_identity)?;
    let mut pake_a: Vec<u8> = Vec::new();
    if mode == MODE_CODE {
        if hello.pake_msg_a.len() != liora_crypto::pake::PAKE_MESSAGE_LEN {
            return Err("bad pake_msg_a".into());
        }
        pake_a = hello.pake_msg_a.clone();
    } else if !hello.pake_msg_a.is_empty() {
        return Err("unexpected pake_msg_a".into());
    }

    // Resolve the claimed offer or synthesize plausible values (doc 06 Â§6.1/Â§6.2).
    let mut offer_id: [u8; 16] = [0u8; 16];
    let mut qr_secret: Option<[u8; 32]> = None;
    let mut code_str = String::new();
    let mut offer_role: u8 = ROLE_HOST_RECEIVER;
    let mut real_offer = false;
    {
        let slot_guard = slot.lock().expect("offer slot mutex");
        if mode == MODE_QR {
            if hello.offer_id.len() != 16 {
                return Err("bad offer id".into());
            }
            offer_id.copy_from_slice(&hello.offer_id);
            match slot_guard.offer.as_ref().filter(|o| o.id == offer_id) {
                Some(o) => {
                    real_offer = true;
                    qr_secret = Some(o.secret);
                    offer_role = o.role;
                }
                None => {
                    offer_role = ROLE_HOST_RECEIVER;
                }
            }
        } else {
            match slot_guard.offer.as_ref() {
                Some(o) => {
                    real_offer = true;
                    offer_id = o.id;
                    code_str = String::from_utf8_lossy(&o.code).into_owned();
                    offer_role = o.role;
                }
                None => {
                    offer_id = random_offer_id();
                    code_str = random_code_string();
                    offer_role = ROLE_HOST_RECEIVER;
                }
            }
        }
    }

    hsdbg!(
        "host: offer resolved real_offer={real_offer} offer_role={offer_role} has_secret={}",
        qr_secret.is_some()
    );

    // SPAKE2 responder (CODE only).
    let mut responder = if mode == MODE_CODE {
        Some(PakeResponder::start(&code_str, &offer_id).map_err(|e| format!("pake start: {e}"))?)
    } else {
        None
    };
    let pake_b: Vec<u8> = responder
        .as_ref()
        .map(|r| r.message().to_vec())
        .unwrap_or_default();

    // Exporter bound to the offer ID; nonces, transcript, phrase.
    let ctx = bind_context(&offer_id);
    let exporter = ch
        .tls
        .export(EXPORTER_LABEL_BIND, &ctx)
        .map_err(|e| format!("export: {e}"))?;
    let server_nonce = liora_crypto::rng::bytes::<32>().map_err(|e| e.to_string())?;
    let server_identity_canon = local.public.canon();
    let client_identity_canon = client_identity.canon();
    let t = Transcript {
        mode,
        offer_role,
        offer_id: &offer_id,
        client_nonce: &client_nonce,
        server_nonce: &server_nonce,
        server_cert_spki_sha256: &cert_hash,
        exporter_32: &exporter,
        client_identity_canon: &client_identity_canon,
        server_identity_canon: &server_identity_canon,
        client_capabilities: client_caps,
        server_capabilities: LOCAL_CAPS,
        pake_msg_a: &pake_a,
        pake_msg_b: &pake_b,
    }
    .compute_t();

    ch.send(msg::envelope::Body::PairChallenge(msg::PairChallenge {
        mode: mode as u32,
        offer_id: offer_id.to_vec(),
        server_nonce: server_nonce.to_vec(),
        server_identity: Some(identity_to_msg(&local.public)),
        server_cert_spki_sha256: cert_hash.to_vec(),
        capabilities: LOCAL_CAPS,
        pake_msg_b: pake_b,
    }))?;

    // Wait for the connector's confirmation.
    let confirm = match ch.recv(5000) {
        Ok(b) => b,
        Err(e) => {
            hsdbg!("host: recv PairConfirm error: {e:?}");
            if let Some(s) = qr_secret.as_mut() {
                s.zeroize();
            }
            return Err(e.into());
        }
    };
    hsdbg!(
        "host: got confirmation variant={:?}",
        std::mem::discriminant(&confirm)
    );
    let mut mac_ok = false;
    let mut host_mac = [0u8; 32];
    if let msg::envelope::Body::PairConfirm(pc) = &confirm {
        if pc.mac.len() == 32 {
            let mut got = [0u8; 32];
            got.copy_from_slice(&pc.mac);
            if mode == MODE_QR {
                if let Some(secret) = qr_secret.as_ref() {
                    let expected_c = qr_client_confirm(secret, &t);
                    if ct_eq(&got, &expected_c) {
                        mac_ok = true;
                        host_mac = qr_host_confirm(secret, &t);
                    }
                }
            } else if let Some(resp) = responder.take() {
                match resp.finish(&pake_a) {
                    Ok(k) => {
                        let (_kc, expected_c) = pake_confirm_connector(k.expose(), &t);
                        if ct_eq(&got, &expected_c) {
                            mac_ok = true;
                            host_mac = pake_confirm_host(k.expose(), &t).1;
                        }
                    }
                    Err(_) => {}
                }
            }
            got.zeroize();
        }
    }
    if let Some(s) = qr_secret.as_mut() {
        s.zeroize();
    }

    hsdbg!("host: mac_ok={mac_ok}");
    if !mac_ok {
        // Count a failure against a matching real open offer.
        {
            let mut slot_guard = slot.lock().expect("offer slot mutex");
            let matching = match slot_guard.offer.as_ref() {
                Some(o) if mode == MODE_QR => o.id == offer_id,
                Some(_) => true,
                None => false,
            };
            if matching {
                slot_guard.failures = slot_guard.failures.saturating_add(1);
                if slot_guard.failures >= 5 {
                    slot_guard.offer = None;
                    slot_guard.locked = true;
                }
            }
        }
        std::thread::sleep(Duration::from_millis(250));
        let _ = ch.send(msg::envelope::Body::PairFailed(msg::PairFailed { code: 1 }));
        return Err("pairing confirmation failed".into());
    }

    // Atomic claim: take the offer only if still open and unexpired.
    let claimed = {
        let mut slot_guard = slot.lock().expect("offer slot mutex");
        let eligible = slot_guard
            .offer
            .as_ref()
            .map(|o| o.id == offer_id && Instant::now() < o.expires)
            .unwrap_or(false)
            && slot_guard.failures < 5;
        let mut ok = false;
        if eligible {
            // Dropping the offer zeroizes the QR secret and code.
            let _taken = slot_guard.offer.take();
            ok = real_offer;
        }
        ok
    };
    hsdbg!("host: claimed={claimed}");
    if !claimed {
        std::thread::sleep(Duration::from_millis(200));
        let _ = ch.send(msg::envelope::Body::PairFailed(msg::PairFailed { code: 1 }));
        return Err("offer unavailable".into());
    }

    // Host confirmation, then host identity auth.
    ch.send(msg::envelope::Body::PairConfirm(msg::PairConfirm {
        mac: host_mac.to_vec(),
    }))?;
    let m = identity_auth_message(&t);
    let sig = local
        .secrets
        .sign(&m)
        .map_err(|e| format!("identity sign: {e}"))?;
    ch.send(msg::envelope::Body::IdentityAuth(msg::IdentityAuth {
        ed25519_sig: sig.ed25519_sig.to_vec(),
        mldsa65_sig: sig.mldsa65_sig.to_vec(),
    }))?;

    // Verify the connector's IdentityAuth.
    let client_auth = match ch.recv(3000) {
        Ok(msg::envelope::Body::IdentityAuth(a)) => a,
        Ok(_) => return Err("expected IdentityAuth".into()),
        Err(e) => return Err(e.into()),
    };
    DeviceIdentity::verify_identity_auth(
        &client_identity,
        &t,
        &client_auth.ed25519_sig,
        &client_auth.mldsa65_sig,
    )?;

    let (session_id, phrase) = derive_session(&exporter, &t);
    Ok(SessionInfo {
        tls: ch.tls,
        seq_tx: 3,
        seq_rx: 3,
        mode,
        offer_role,
        session_id,
        phrase,
        t,
        exporter,
        peer_identity: client_identity,
        peer_alias: None,
        is_sender: offer_role == ROLE_HOST_SENDER,
        peer_caps: client_caps,
    })
}

// ---------------------------------------------------------------------------
// Connector handshake
// ---------------------------------------------------------------------------

fn connect_tls(
    ip: Ipv4Addr,
    port: u16,
    pin: Option<[u8; 32]>,
    observed: &mut Option<[u8; 32]>,
    allow_loopback: bool,
) -> Result<TlsConn, String> {
    let allowed = if allow_loopback && ip.is_loopback() {
        true
    } else {
        liora_discovery::is_local_lan_target(ip)
    };
    if !allowed {
        return Err("endpoint outside local LAN scope".into());
    }
    let sock =
        TcpStream::connect_timeout(&SocketAddr::from((ip, port)), Duration::from_millis(1500))
            .map_err(|e| format!("connect: {e}"))?;
    let _ = sock.set_nodelay(true);
    let _ = sock.set_read_timeout(Some(Duration::from_millis(3000)));
    let _ = sock.set_write_timeout(Some(Duration::from_millis(3000)));
    let (cfg, obs) = tls::client_config(pin, ALPN_CTRL).map_err(|e| format!("tls config: {e}"))?;
    let conn = tls::client_connection(cfg).map_err(|e| format!("tls init: {e}"))?;
    let mut tls_conn = TlsConn::client(conn, sock);
    tls_conn.finish_handshake(Duration::from_millis(3000))?;
    if tls_conn.alpn() != Some(ALPN_CTRL) {
        return Err("ALPN mismatch".into());
    }
    *observed = tls::observed_spki(&obs);
    Ok(tls_conn)
}

fn tcp_connect(ip: Ipv4Addr, port: u16, allow_loopback: bool) -> Result<TlsConn, String> {
    let mut observed = None;
    let pin = None;
    let conn = connect_tls(ip, port, pin, &mut observed, allow_loopback)?;
    Ok(conn)
}

fn connect_pinned(
    ip: Ipv4Addr,
    port: u16,
    pin: [u8; 32],
    allow_loopback: bool,
) -> Result<(TlsConn, [u8; 32]), String> {
    let mut observed = None;
    let conn = connect_tls(ip, port, Some(pin), &mut observed, allow_loopback)?;
    let obs = observed.ok_or_else(|| "no observed SPKI".to_string())?;
    if !ct_eq(&obs, &pin) {
        return Err("SPKI pin mismatch".into());
    }
    Ok((conn, obs))
}

fn is_target_allowed(ip: Ipv4Addr, allow_loopback: bool) -> bool {
    (allow_loopback && ip.is_loopback()) || liora_discovery::is_local_lan_target(ip)
}

/// Join a host offer by scanning its QR URI.
pub fn join_qr(
    uri: &PairUri,
    local: &DeviceIdentity,
    allow_loopback: bool,
) -> Result<SessionInfo, JoinError> {
    // Try each IPv4 host endpoint in order; QR cert SPKI is pinned.
    let targets: Vec<Ipv4Addr> = uri
        .hosts
        .iter()
        .filter_map(|h| match h {
            std::net::IpAddr::V4(v4) => Some(*v4),
            _ => None,
        })
        .collect();
    let mut connected: Option<(TlsConn, [u8; 32])> = None;
    for ip in &targets {
        if !is_target_allowed(*ip, allow_loopback) {
            continue;
        }
        match connect_pinned(*ip, uri.port, uri.cert_spki_sha256, allow_loopback) {
            Ok(x) => {
                connected = Some(x);
                break;
            }
            Err(_) => continue,
        }
    }
    let (tls_conn, observed) = connected.ok_or(JoinError::Unreachable)?;
    if !ct_eq(&observed, &uri.cert_spki_sha256) {
        hsdbg!("connector: observed SPKI != QR pin");
        return Err(JoinError::Unreachable);
    }
    hsdbg!("connector: TLS connected, sending PairHello");

    let mut ch = HsChannel::new(tls_conn);
    let client_nonce =
        liora_crypto::rng::bytes::<32>().map_err(|e| JoinError::Local(e.to_string()))?;
    ch.send(msg::envelope::Body::PairHello(msg::PairHello {
        mode: MODE_QR as u32,
        offer_id: uri.offer_id.to_vec(),
        client_nonce: client_nonce.to_vec(),
        client_identity: Some(identity_to_msg(&local.public)),
        capabilities: LOCAL_CAPS,
        pake_msg_a: Vec::new(),
    }))
    .map_err(|e| {
        hsdbg!("connector: send PairHello failed: {e}");
        map_after_tls(e)
    })?;

    let challenge = match ch.recv(2000) {
        Ok(msg::envelope::Body::PairChallenge(c)) => c,
        Ok(msg::envelope::Body::PairFailed(_)) => {
            hsdbg!("connector: got PairFailed");
            return Err(JoinError::Refused);
        }
        Ok(other) => {
            hsdbg!("connector: expected challenge, got {other:?}");
            return Err(JoinError::Refused);
        }
        Err(e) => {
            hsdbg!("connector: recv challenge error: {e:?}");
            if matches!(e, HsError::VersionUnsupported) {
                return Err(JoinError::VersionUnsupported);
            }
            return Err(JoinError::Refused);
        }
    };
    hsdbg!(
        "connector: got PairChallenge offer_id_match={}",
        challenge.offer_id == uri.offer_id
    );
    if challenge.mode as u8 != MODE_QR {
        return Err(JoinError::Refused);
    }
    if challenge.offer_id.len() != 16 || challenge.offer_id != uri.offer_id {
        return Err(JoinError::Refused);
    }
    let server_nonce =
        fixed32(&challenge.server_nonce, "server nonce").map_err(|_| JoinError::Refused)?;
    let server_identity =
        identity_from_msg(&challenge.server_identity).map_err(|_| JoinError::Refused)?;
    let cert_field =
        fixed32(&challenge.server_cert_spki_sha256, "cert hash").map_err(|_| JoinError::Refused)?;
    if !ct_eq(&cert_field, &observed) || !ct_eq(&cert_field, &uri.cert_spki_sha256) {
        return Err(JoinError::Refused);
    }
    if !challenge.pake_msg_b.is_empty() {
        return Err(JoinError::Refused);
    }

    let ctx = bind_context(&uri.offer_id);
    let exporter = ch
        .tls
        .export(EXPORTER_LABEL_BIND, &ctx)
        .map_err(|_| JoinError::Refused)?;
    let client_identity_canon = local.public.canon();
    let server_identity_canon = server_identity.canon();
    let t = Transcript {
        mode: MODE_QR,
        offer_role: uri.role.to_u8(),
        offer_id: &uri.offer_id,
        client_nonce: &client_nonce,
        server_nonce: &server_nonce,
        server_cert_spki_sha256: &cert_field,
        exporter_32: &exporter,
        client_identity_canon: &client_identity_canon,
        server_identity_canon: &server_identity_canon,
        client_capabilities: LOCAL_CAPS,
        server_capabilities: challenge.capabilities,
        pake_msg_a: &[],
        pake_msg_b: &[],
    }
    .compute_t();

    let mut secret = uri.secret;
    let mac_c = qr_client_confirm(&secret, &t);
    let expected_host = qr_host_confirm(&secret, &t);
    secret.zeroize();
    ch.send(msg::envelope::Body::PairConfirm(msg::PairConfirm {
        mac: mac_c.to_vec(),
    }))
    .map_err(map_after_tls)?;

    // Host confirmation.
    match ch.recv(2000) {
        Ok(msg::envelope::Body::PairConfirm(pc)) => {
            if pc.mac.len() != 32 || !ct_eq(&pc.mac, &expected_host) {
                hsdbg!(
                    "connector: host confirm MAC mismatch (len={})",
                    pc.mac.len()
                );
                return Err(JoinError::Refused);
            }
            hsdbg!("connector: host confirm MAC ok");
        }
        Ok(msg::envelope::Body::PairFailed(_)) => {
            hsdbg!("connector: host sent PairFailed");
            return Err(JoinError::Refused);
        }
        Err(e) => {
            hsdbg!("connector: recv host confirm error: {e:?}");
            if matches!(e, HsError::VersionUnsupported) {
                return Err(JoinError::VersionUnsupported);
            }
            return Err(JoinError::Refused);
        }
        Ok(_) => return Err(JoinError::Refused),
    }
    // Host IdentityAuth.
    verify_peer_identity(&mut ch, &server_identity, &t)?;
    hsdbg!("connector: handshake complete");

    // Connector IdentityAuth.
    send_own_identity(&mut ch, local, &t).map_err(map_after_tls)?;

    let (session_id, phrase) = derive_session(&exporter, &t);
    Ok(SessionInfo {
        tls: ch.tls,
        seq_tx: 3,
        seq_rx: 3,
        mode: MODE_QR,
        offer_role: uri.role.to_u8(),
        session_id,
        phrase,
        t,
        exporter,
        peer_identity: server_identity,
        peer_alias: None,
        is_sender: uri.role == liora_crypto::qr::HostRole::Receiver,
        peer_caps: challenge.capabilities,
    })
}

fn map_after_tls(e: String) -> JoinError {
    if e.contains("version unsupported") {
        JoinError::VersionUnsupported
    } else {
        JoinError::Refused
    }
}

fn send_own_identity(
    ch: &mut HsChannel,
    local: &DeviceIdentity,
    t: &[u8; 32],
) -> Result<(), String> {
    let m = identity_auth_message(t);
    let sig = local
        .secrets
        .sign(&m)
        .map_err(|e| format!("identity sign: {e}"))?;
    ch.send(msg::envelope::Body::IdentityAuth(msg::IdentityAuth {
        ed25519_sig: sig.ed25519_sig.to_vec(),
        mldsa65_sig: sig.mldsa65_sig.to_vec(),
    }))
}

fn verify_peer_identity(
    ch: &mut HsChannel,
    peer: &liora_crypto::identity::IdentityPublic,
    t: &[u8; 32],
) -> Result<(), JoinError> {
    let auth = match ch.recv(2000) {
        Ok(msg::envelope::Body::IdentityAuth(a)) => a,
        Err(HsError::VersionUnsupported) => return Err(JoinError::VersionUnsupported),
        _ => return Err(JoinError::Refused),
    };
    DeviceIdentity::verify_identity_auth(peer, t, &auth.ed25519_sig, &auth.mldsa65_sig)
        .map_err(|_| JoinError::Refused)
}

fn connect_unpinned(
    ip: Ipv4Addr,
    port: u16,
    allow_loopback: bool,
) -> Result<(TlsConn, [u8; 32]), String> {
    if !is_target_allowed(ip, allow_loopback) {
        return Err("endpoint outside local LAN scope".into());
    }
    let sock =
        TcpStream::connect_timeout(&SocketAddr::from((ip, port)), Duration::from_millis(1500))
            .map_err(|e| format!("connect: {e}"))?;
    let _ = sock.set_nodelay(true);
    let _ = sock.set_read_timeout(Some(Duration::from_millis(3000)));
    let _ = sock.set_write_timeout(Some(Duration::from_millis(3000)));
    let (cfg, obs) = tls::client_config(None, ALPN_CTRL).map_err(|e| format!("tls config: {e}"))?;
    let conn = tls::client_connection(cfg).map_err(|e| format!("tls init: {e}"))?;
    let mut tls_conn = TlsConn::client(conn, sock);
    tls_conn.finish_handshake(Duration::from_millis(3000))?;
    if tls_conn.alpn() != Some(ALPN_CTRL) {
        return Err("ALPN mismatch".into());
    }
    let observed = tls::observed_spki(&obs).ok_or_else(|| "no observed SPKI".to_string())?;
    Ok((tls_conn, observed))
}

/// Join a host offer with the 8-character manual code (CODE flow).
///
/// `offer_role` is the host's role (`ROLE_HOST_RECEIVER` when a sender enters
/// the code, `ROLE_HOST_SENDER` when a receiver enters it).
pub fn join_code(
    code_input: &str,
    offer_role: u8,
    targets: &[(Ipv4Addr, u16)],
    local: &DeviceIdentity,
    allow_loopback: bool,
) -> Result<SessionInfo, JoinError> {
    let norm = codec::normalize(code_input).map_err(|_| JoinError::Refused)?;
    let code_str = String::from_utf8_lossy(&norm).into_owned();

    let mut connected: Option<(TlsConn, [u8; 32])> = None;
    for (ip, port) in targets {
        if let Ok(x) = connect_unpinned(*ip, *port, allow_loopback) {
            connected = Some(x);
            break;
        }
    }
    let (tls_conn, observed) = connected.ok_or(JoinError::Unreachable)?;

    // pA = xG + wM does not depend on identities: generate it before knowing
    // the offer ID, then bind the real ID at finish (doc 06 Â§6.2).
    let deferred = PakeInitiator::start_deferred(&code_str).map_err(|_| JoinError::Refused)?;
    let msg_a = deferred.message().to_vec();

    let mut ch = HsChannel::new(tls_conn);
    let client_nonce = random_nonce();
    ch.send(msg::envelope::Body::PairHello(msg::PairHello {
        mode: MODE_CODE as u32,
        offer_id: Vec::new(),
        client_nonce: client_nonce.to_vec(),
        client_identity: Some(identity_to_msg(&local.public)),
        capabilities: LOCAL_CAPS,
        pake_msg_a: msg_a.clone(),
    }))
    .map_err(map_after_tls)?;

    let challenge = match ch.recv(2000) {
        Ok(msg::envelope::Body::PairChallenge(c)) => c,
        Ok(msg::envelope::Body::PairFailed(_)) => return Err(JoinError::Refused),
        Ok(_) => return Err(JoinError::Refused),
        Err(HsError::VersionUnsupported) => return Err(JoinError::VersionUnsupported),
        Err(_) => return Err(JoinError::Refused),
    };
    if challenge.mode as u8 != MODE_CODE {
        return Err(JoinError::Refused);
    }
    let offer_id = fixed16(&challenge.offer_id, "offer id").map_err(|_| JoinError::Refused)?;
    let server_nonce =
        fixed32(&challenge.server_nonce, "server nonce").map_err(|_| JoinError::Refused)?;
    let server_identity =
        identity_from_msg(&challenge.server_identity).map_err(|_| JoinError::Refused)?;
    let cert_field =
        fixed32(&challenge.server_cert_spki_sha256, "cert hash").map_err(|_| JoinError::Refused)?;
    if !ct_eq(&cert_field, &observed) {
        return Err(JoinError::Refused);
    }
    if challenge.pake_msg_b.len() != liora_crypto::pake::PAKE_MESSAGE_LEN {
        return Err(JoinError::Refused);
    }

    let ctx = bind_context(&offer_id);
    let exporter = ch
        .tls
        .export(EXPORTER_LABEL_BIND, &ctx)
        .map_err(|_| JoinError::Refused)?;
    let client_identity_canon = local.public.canon();
    let server_identity_canon = server_identity.canon();
    let t = Transcript {
        mode: MODE_CODE,
        offer_role,
        offer_id: &offer_id,
        client_nonce: &client_nonce,
        server_nonce: &server_nonce,
        server_cert_spki_sha256: &cert_field,
        exporter_32: &exporter,
        client_identity_canon: &client_identity_canon,
        server_identity_canon: &server_identity_canon,
        client_capabilities: LOCAL_CAPS,
        server_capabilities: challenge.capabilities,
        pake_msg_a: &msg_a,
        pake_msg_b: &challenge.pake_msg_b,
    }
    .compute_t();

    let k = deferred
        .finish(&offer_id, &challenge.pake_msg_b)
        .map_err(|_| JoinError::Refused)?;
    let (_kc, mac_c) = pake_confirm_connector(k.expose(), &t);
    let (_ks, expected_host) = pake_confirm_host(k.expose(), &t);
    ch.send(msg::envelope::Body::PairConfirm(msg::PairConfirm {
        mac: mac_c.to_vec(),
    }))
    .map_err(map_after_tls)?;

    match ch.recv(2000) {
        Ok(msg::envelope::Body::PairConfirm(pc)) => {
            if pc.mac.len() != 32 || !ct_eq(&pc.mac, &expected_host) {
                return Err(JoinError::Refused);
            }
        }
        Ok(msg::envelope::Body::PairFailed(_)) => return Err(JoinError::Refused),
        Err(HsError::VersionUnsupported) => return Err(JoinError::VersionUnsupported),
        Err(_) => return Err(JoinError::Refused),
        Ok(_) => return Err(JoinError::Refused),
    }
    verify_peer_identity(&mut ch, &server_identity, &t)?;
    send_own_identity(&mut ch, local, &t).map_err(map_after_tls)?;

    let (session_id, phrase) = derive_session(&exporter, &t);
    Ok(SessionInfo {
        tls: ch.tls,
        seq_tx: 3,
        seq_rx: 3,
        mode: MODE_CODE,
        offer_role,
        session_id,
        phrase,
        t,
        exporter,
        peer_identity: server_identity,
        peer_alias: None,
        is_sender: offer_role == ROLE_HOST_RECEIVER,
        peer_caps: challenge.capabilities,
    })
}

// ---------------------------------------------------------------------------
// TRUSTED mode (mutual pinned-identity reconnect, doc 06 §6.4)
// ---------------------------------------------------------------------------

const TRUSTED_FAIL_DELAY: Duration = Duration::from_millis(250);

fn trusted_unavailable(ch: &mut HsChannel) -> String {
    std::thread::sleep(TRUSTED_FAIL_DELAY);
    let _ = ch.send(msg::envelope::Body::PairFailed(msg::PairFailed { code: 1 }));
    "pairing unavailable".into()
}

/// Run the host (receiver) side of a TRUSTED reconnect on an armed trusted
/// listener. Only succeeds when the presented `client_identity` exactly
/// matches a stored trust entry and both sides advertise
/// `CAP_TRUSTED_RECONNECT`.
pub fn host_trusted_handshake(
    tls: TlsConn,
    local: &DeviceIdentity,
    cert_hash: [u8; 32],
    trust: &TrustLookup,
) -> Result<SessionInfo, String> {
    let mut ch = HsChannel::new(tls);
    let hello = match ch.recv(3000) {
        Ok(msg::envelope::Body::PairHello(h)) => h,
        Ok(_) => {
            let _ = ch.send(msg::envelope::Body::PairFailed(msg::PairFailed { code: 1 }));
            return Err("expected PairHello".into());
        }
        Err(e) => return Err(e.into()),
    };
    if hello.mode as u8 != MODE_TRUSTED
        || !hello.offer_id.is_empty()
        || !hello.pake_msg_a.is_empty()
        || hello.capabilities & CAP_TRUSTED_RECONNECT == 0
    {
        return Err(trusted_unavailable(&mut ch));
    }
    let client_nonce = match fixed32(&hello.client_nonce, "client nonce") {
        Ok(n) => n,
        Err(_) => return Err(trusted_unavailable(&mut ch)),
    };
    let client_identity = match identity_from_msg(&hello.client_identity) {
        Ok(i) => i,
        Err(_) => return Err(trusted_unavailable(&mut ch)),
    };
    // Fail-closed: armed listener only accepts stored hybrid identities. The
    // same generic failure is used whether the device is unknown, the keys
    // differ, or the store failed its integrity check.
    let Some(entry) = trust.find_identity(&client_identity) else {
        return Err(trusted_unavailable(&mut ch));
    };
    let client_caps = hello.capabilities;

    let offer_id = [0u8; 16];
    let ctx = bind_context(&offer_id);
    let exporter = ch
        .tls
        .export(EXPORTER_LABEL_BIND, &ctx)
        .map_err(|_| trusted_unavailable(&mut ch))?;
    let server_nonce =
        liora_crypto::rng::bytes::<32>().map_err(|_| trusted_unavailable(&mut ch))?;
    let client_identity_canon = client_identity.canon();
    let server_identity_canon = local.public.canon();
    let t = Transcript {
        mode: MODE_TRUSTED,
        offer_role: ROLE_HOST_RECEIVER,
        offer_id: &offer_id,
        client_nonce: &client_nonce,
        server_nonce: &server_nonce,
        server_cert_spki_sha256: &cert_hash,
        exporter_32: &exporter,
        client_identity_canon: &client_identity_canon,
        server_identity_canon: &server_identity_canon,
        client_capabilities: client_caps,
        server_capabilities: LOCAL_CAPS,
        pake_msg_a: &[],
        pake_msg_b: &[],
    }
    .compute_t();

    ch.send(msg::envelope::Body::PairChallenge(msg::PairChallenge {
        mode: MODE_TRUSTED as u32,
        offer_id: offer_id.to_vec(),
        server_nonce: server_nonce.to_vec(),
        server_identity: Some(identity_to_msg(&local.public)),
        server_cert_spki_sha256: cert_hash.to_vec(),
        capabilities: LOCAL_CAPS,
        pake_msg_b: Vec::new(),
    }))
    .map_err(|_| trusted_unavailable(&mut ch))?;
    send_own_identity(&mut ch, local, &t).map_err(|_| trusted_unavailable(&mut ch))?;

    // Both parties must verify the peer's hybrid IdentityAuth before auth.
    let client_auth = match ch.recv(3000) {
        Ok(msg::envelope::Body::IdentityAuth(a)) => a,
        _ => return Err(trusted_unavailable(&mut ch)),
    };
    if DeviceIdentity::verify_identity_auth(
        &client_identity,
        &t,
        &client_auth.ed25519_sig,
        &client_auth.mldsa65_sig,
    )
    .is_err()
    {
        return Err(trusted_unavailable(&mut ch));
    }

    let (session_id, phrase) = derive_session(&exporter, &t);
    Ok(SessionInfo {
        tls: ch.tls,
        seq_tx: 2,
        seq_rx: 2,
        mode: MODE_TRUSTED,
        offer_role: ROLE_HOST_RECEIVER,
        session_id,
        phrase,
        t,
        exporter,
        peer_identity: client_identity,
        peer_alias: Some(entry.alias.clone()),
        is_sender: false,
        peer_caps: client_caps,
    })
}

/// Join a device that is armed for trusted receive. The server's hybrid
/// identity must exactly match a stored trust entry; the TLS certificate SPKI
/// observed on the wire must equal the challenge's reported hash before any
/// identity material is sent.
pub fn join_trusted_lookup(
    targets: &[(Ipv4Addr, u16)],
    local: &DeviceIdentity,
    trust: &TrustLookup,
    allow_loopback: bool,
) -> Result<SessionInfo, JoinError> {
    let mut connected: Option<(TlsConn, [u8; 32])> = None;
    for (ip, port) in targets {
        if let Ok(x) = connect_unpinned(*ip, *port, allow_loopback) {
            connected = Some(x);
            break;
        }
    }
    let (tls_conn, observed) = connected.ok_or(JoinError::Unreachable)?;
    let mut ch = HsChannel::new(tls_conn);
    let client_nonce = random_nonce();
    ch.send(msg::envelope::Body::PairHello(msg::PairHello {
        mode: MODE_TRUSTED as u32,
        offer_id: Vec::new(),
        client_nonce: client_nonce.to_vec(),
        client_identity: Some(identity_to_msg(&local.public)),
        capabilities: LOCAL_CAPS,
        pake_msg_a: Vec::new(),
    }))
    .map_err(map_after_tls)?;

    let challenge = match ch.recv(2000) {
        Ok(msg::envelope::Body::PairChallenge(c)) => c,
        Ok(msg::envelope::Body::PairFailed(_)) => return Err(JoinError::Refused),
        Ok(_) => return Err(JoinError::Refused),
        Err(HsError::VersionUnsupported) => return Err(JoinError::VersionUnsupported),
        Err(_) => return Err(JoinError::Refused),
    };
    if challenge.mode as u8 != MODE_TRUSTED {
        return Err(JoinError::Refused);
    }
    if challenge.offer_id.len() != 16 || challenge.offer_id.iter().any(|b| *b != 0) {
        return Err(JoinError::Refused);
    }
    if !challenge.pake_msg_b.is_empty() || challenge.capabilities & CAP_TRUSTED_RECONNECT == 0 {
        return Err(JoinError::Refused);
    }
    let server_nonce =
        fixed32(&challenge.server_nonce, "server nonce").map_err(|_| JoinError::Refused)?;
    let server_identity =
        identity_from_msg(&challenge.server_identity).map_err(|_| JoinError::Refused)?;
    let cert_field =
        fixed32(&challenge.server_cert_spki_sha256, "cert hash").map_err(|_| JoinError::Refused)?;
    if !ct_eq(&cert_field, &observed) {
        return Err(JoinError::Refused);
    }
    // Exact pinned hybrid identity lookup before sending anything else.
    let Some(entry) = trust.find_identity(&server_identity) else {
        return Err(JoinError::Refused);
    };

    let offer_id = [0u8; 16];
    let ctx = bind_context(&offer_id);
    let exporter = ch
        .tls
        .export(EXPORTER_LABEL_BIND, &ctx)
        .map_err(|_| JoinError::Refused)?;
    let client_identity_canon = local.public.canon();
    let server_identity_canon = server_identity.canon();
    let t = Transcript {
        mode: MODE_TRUSTED,
        offer_role: ROLE_HOST_RECEIVER,
        offer_id: &offer_id,
        client_nonce: &client_nonce,
        server_nonce: &server_nonce,
        server_cert_spki_sha256: &cert_field,
        exporter_32: &exporter,
        client_identity_canon: &client_identity_canon,
        server_identity_canon: &server_identity_canon,
        client_capabilities: LOCAL_CAPS,
        server_capabilities: challenge.capabilities,
        pake_msg_a: &[],
        pake_msg_b: &[],
    }
    .compute_t();

    // Host IdentityAuth (no PairConfirm in TRUSTED mode).
    verify_peer_identity(&mut ch, &server_identity, &t)?;
    // Both sides verify before Authenticated: send our own IdentityAuth.
    send_own_identity(&mut ch, local, &t).map_err(map_after_tls)?;

    let (session_id, phrase) = derive_session(&exporter, &t);
    Ok(SessionInfo {
        tls: ch.tls,
        seq_tx: 2,
        seq_rx: 2,
        mode: MODE_TRUSTED,
        offer_role: ROLE_HOST_RECEIVER,
        session_id,
        phrase,
        t,
        exporter,
        peer_identity: server_identity,
        peer_alias: Some(entry.alias.clone()),
        is_sender: true,
        peer_caps: challenge.capabilities,
    })
}
