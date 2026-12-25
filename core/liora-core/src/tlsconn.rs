//! TLS transport wrapper and the sequenced control connection loop.

use std::collections::VecDeque;
use std::io::{self, Read, Write};
use std::net::TcpStream;
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::{Duration, Instant};

use liora_crypto::tls::{self, TlsError};
use liora_crypto::{EXPORTER_LEN, SPKI_HASH_LEN};
use liora_proto::framing::{PROTOCOL_VERSION, encode_envelope, parse_envelope};
use liora_proto::msg;
use rustls::{ClientConnection, ServerConnection, StreamOwned};

use liora_crypto::rng;

/// Debug trace, enabled with the `LIORA_DEBUG` environment variable.
macro_rules! cdbg {
    ($($arg:tt)*) => {
        if std::env::var_os("LIORA_DEBUG").is_some() {
            eprintln!("[liora-ctrl] {}", format!($($arg)*));
        }
    };
}

/// Maximum plaintext/TLS bytes rustls buffers internally per connection.
/// Sized to hold a quarter of a 4 MiB part so framing does not degrade into
/// 64 KiB round trips on high-throughput LAN links.
const TLS_BUFFER_LIMIT: usize = 1024 * 1024;

/// Client or server TLS stream over a TCP socket.
pub enum TlsConn {
    /// Client-side connection.
    Client(StreamOwned<ClientConnection, TcpStream>),
    /// Server-side connection.
    Server(StreamOwned<ServerConnection, TcpStream>),
}

impl TlsConn {
    /// Wrap an established (or still handshaking) client connection.
    pub fn client(mut conn: ClientConnection, sock: TcpStream) -> Self {
        // Default rustls buffering is 64 KiB; a 4 MiB DATA part otherwise takes
        // ~64 encrypt/write syscall rounds per frame. A larger limit lets each
        // round absorb far more of a part and keeps LAN throughput high.
        conn.set_buffer_limit(Some(TLS_BUFFER_LIMIT));
        TlsConn::Client(StreamOwned::new(conn, sock))
    }

    /// Wrap an established (or still handshaking) server connection.
    pub fn server(mut conn: ServerConnection, sock: TcpStream) -> Self {
        conn.set_buffer_limit(Some(TLS_BUFFER_LIMIT));
        TlsConn::Server(StreamOwned::new(conn, sock))
    }

    /// Underlying socket access.
    pub fn socket(&self) -> &TcpStream {
        match self {
            TlsConn::Client(s) => &s.sock,
            TlsConn::Server(s) => &s.sock,
        }
    }

    /// Negotiated ALPN protocol, if any.
    pub fn alpn(&self) -> Option<&[u8]> {
        match self {
            TlsConn::Client(s) => s.conn.alpn_protocol(),
            TlsConn::Server(s) => s.conn.alpn_protocol(),
        }
    }

    /// Complete the TLS 1.3 handshake within `timeout`. Afterwards the socket
    /// is switched to a short read timeout for polled control I/O.
    pub fn finish_handshake(&mut self, timeout: Duration) -> Result<(), String> {
        let deadline = Instant::now() + timeout;
        loop {
            let (done, res) = match self {
                TlsConn::Client(s) => {
                    let done = !s.conn.is_handshaking();
                    if done {
                        (true, Ok(()))
                    } else {
                        match s.conn.complete_io(&mut s.sock) {
                            Ok(_) => (false, Ok(())),
                            Err(e) => (false, Err(e)),
                        }
                    }
                }
                TlsConn::Server(s) => {
                    let done = !s.conn.is_handshaking();
                    if done {
                        (true, Ok(()))
                    } else {
                        match s.conn.complete_io(&mut s.sock) {
                            Ok(_) => (false, Ok(())),
                            Err(e) => (false, Err(e)),
                        }
                    }
                }
            };
            if done {
                break;
            }
            match res {
                Ok(()) => {
                    if Instant::now() >= deadline {
                        return Err("TLS handshake timed out".into());
                    }
                }
                Err(e)
                    if matches!(
                        e.kind(),
                        io::ErrorKind::WouldBlock
                            | io::ErrorKind::TimedOut
                            | io::ErrorKind::Interrupted
                    ) =>
                {
                    if Instant::now() >= deadline {
                        return Err("TLS handshake timed out".into());
                    }
                }
                Err(e) => return Err(format!("TLS handshake failed: {e}")),
            }
        }
        let _ = self
            .socket()
            .set_read_timeout(Some(Duration::from_millis(15)));
        Ok(())
    }

    /// Switch to a blocking read timeout (used on data sockets).
    pub fn set_read_timeout(&self, timeout: Option<Duration>) {
        let _ = self.socket().set_read_timeout(timeout);
    }

    /// Switch the write timeout (used on data sockets).
    pub fn set_write_timeout(&self, timeout: Option<Duration>) {
        let _ = self.socket().set_write_timeout(timeout);
    }

    /// Compute a TLS exporter from the completed handshake.
    pub fn export(&mut self, label: &[u8], context: &[u8]) -> Result<[u8; EXPORTER_LEN], TlsError> {
        match self {
            TlsConn::Client(s) => tls::export_client(&mut s.conn, label, context),
            TlsConn::Server(s) => tls::export_server(&mut s.conn, label, context),
        }
    }
}

impl Read for TlsConn {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        match self {
            TlsConn::Client(s) => s.read(buf),
            TlsConn::Server(s) => s.read(buf),
        }
    }
}

impl Write for TlsConn {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        match self {
            TlsConn::Client(s) => s.write(buf),
            TlsConn::Server(s) => s.write(buf),
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        match self {
            TlsConn::Client(s) => s.flush(),
            TlsConn::Server(s) => s.flush(),
        }
    }
}

/// One incoming control message with its envelope byte length.
pub struct Incoming {
    /// Decoded oneof body.
    pub body: msg::envelope::Body,
    /// Encoded Envelope protobuf length (for manifest aggregate accounting).
    pub envelope_len: usize,
}

/// Sequenced, heartbeat-equipped control connection pump.
///
/// Outgoing bodies arrive through an mpsc receiver and are wrapped here with
/// the current epoch and per-direction sequence. Incoming frames are buffered
/// and strictly validated for version, epoch and sequence.
pub struct CtrlConn {
    tls: TlsConn,
    out_rx: Receiver<msg::envelope::Body>,
    read_buf: Vec<u8>,
    inbox: VecDeque<Incoming>,
    /// Current epoch (0 for the initial session).
    pub epoch: u32,
    /// Next outgoing sequence number.
    pub seq_tx: u32,
    /// Next expected incoming sequence number.
    pub seq_rx: u32,
    last_rx: Instant,
    last_tx: Instant,
    closed: bool,
    /// Debug role tag ("sender"/"receiver"), set by the engine.
    pub tag: &'static str,
}

impl CtrlConn {
    /// Build a control pump over an authenticated TLS stream.
    pub fn new(
        tls: TlsConn,
        out_rx: Receiver<msg::envelope::Body>,
        seq_tx: u32,
        seq_rx: u32,
    ) -> Self {
        CtrlConn {
            tls,
            out_rx,
            read_buf: Vec::with_capacity(8192),
            inbox: VecDeque::new(),
            epoch: 0,
            seq_tx,
            seq_rx,
            last_rx: Instant::now(),
            last_tx: Instant::now(),
            closed: false,
            tag: "",
        }
    }

    /// Send one body immediately with the next sequence number.
    pub fn send_now(&mut self, body: msg::envelope::Body) -> Result<(), String> {
        let env = msg::Envelope {
            protocol_version: PROTOCOL_VERSION,
            epoch: self.epoch,
            seq: self.seq_tx,
            body: Some(body),
        };
        let frame = encode_envelope(&env).map_err(|e| format!("encode control: {e}"))?;
        cdbg!(
            "[{}] send_now seq={} body={:?} bytes={}",
            self.tag,
            env.seq,
            env.body,
            frame.len()
        );
        self.tls
            .write_all(&frame)
            .map_err(|e| format!("control write: {e}"))?;
        self.tls
            .flush()
            .map_err(|e| format!("control flush: {e}"))?;
        self.seq_tx = self.seq_tx.wrapping_add(1);
        self.last_tx = Instant::now();
        Ok(())
    }

    fn pump_read(&mut self) -> Result<(), String> {
        // Parse any complete frames already buffered.
        loop {
            if let Some(item) = self.parse_buffered()? {
                self.inbox.push_back(item);
                if self.inbox.len() >= 8 {
                    return Ok(());
                }
                continue;
            }
            let mut tmp = [0u8; 8192];
            match self.tls.read(&mut tmp) {
                Ok(0) => return Err("connection closed".into()),
                Ok(n) => {
                    cdbg!(
                        "[{}] pump_read got {n} bytes (buf now {})",
                        self.tag,
                        self.read_buf.len() + n
                    );
                    self.read_buf.extend_from_slice(&tmp[..n]);
                }
                Err(e)
                    if matches!(
                        e.kind(),
                        io::ErrorKind::WouldBlock
                            | io::ErrorKind::TimedOut
                            | io::ErrorKind::Interrupted
                    ) =>
                {
                    return Ok(());
                }
                Err(e) => return Err(format!("control read: {e}")),
            }
        }
    }

    fn parse_buffered(&mut self) -> Result<Option<Incoming>, String> {
        if self.read_buf.len() < 4 {
            return Ok(None);
        }
        let frame_len = u32::from_be_bytes([
            self.read_buf[0],
            self.read_buf[1],
            self.read_buf[2],
            self.read_buf[3],
        ]);
        if frame_len <= 1 || frame_len > 65_536 {
            return Err("protocol error: bad control frame length".into());
        }
        let total = 4usize + frame_len as usize;
        if self.read_buf.len() < total {
            return Ok(None);
        }
        if self.read_buf[4] != 0x10 {
            return Err("protocol error: unexpected control frame type".into());
        }
        let body_bytes = self.read_buf[5..total].to_vec();
        self.read_buf.drain(..total);
        let env = parse_envelope(&body_bytes).map_err(|e| format!("protocol error: {e}"))?;
        cdbg!(
            "[{}] parse_envelope epoch={} seq={} (want seq={}) body={:?}",
            self.tag,
            env.epoch,
            env.seq,
            self.seq_rx,
            env.body
        );
        if env.epoch != self.epoch {
            return Err("protocol error: unexpected epoch".into());
        }
        if env.seq != self.seq_rx {
            return Err("protocol error: unexpected sequence".into());
        }
        self.seq_rx = self.seq_rx.wrapping_add(1);
        self.last_rx = Instant::now();
        let Some(body) = env.body else {
            // Envelope without a body: skip it (forward-compatible no-op).
            return self.parse_buffered();
        };
        Ok(Some(Incoming {
            body,
            envelope_len: body_bytes.len(),
        }))
    }

    /// Advance the loop: flush queued outgoing messages, send heartbeats, then
    /// return the next incoming message if available. `Ok(None)` means "idle
    /// tick, call again".
    pub fn tick(&mut self, allow_send: bool) -> Result<Option<Incoming>, String> {
        if !allow_send {
            // Still allow queued terminal messages? No: caller decides.
        }
        loop {
            match self.out_rx.try_recv() {
                Ok(body) => self.send_now(body)?,
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => break,
            }
        }
        if allow_send && self.last_tx.elapsed() >= Duration::from_secs(2) {
            let nonce = rng::bytes::<8>()
                .map(|b| u64::from_le_bytes(b))
                .unwrap_or(0);
            self.send_now(msg::envelope::Body::Ping(msg::Ping { nonce }))?;
        }
        if let Some(item) = self.inbox.pop_front() {
            cdbg!(
                "[{}] tick -> inbox item (seq_tx={} seq_rx={})",
                self.tag,
                self.seq_tx,
                self.seq_rx
            );
            return Ok(Some(item));
        }
        if let Err(e) = self.pump_read() {
            // The read failed (typically the peer closed after sending its
            // final messages). Frames already parsed into the inbox before the
            // failure are still valid and in-sequence â€” deliver them before
            // surfacing the error, otherwise terminal messages like
            // ManifestDecision/SessionComplete would be dropped.
            if let Some(item) = self.inbox.pop_front() {
                cdbg!(
                    "[{}] tick -> inbox item after read error (seq_tx={})",
                    self.tag,
                    self.seq_tx
                );
                return Ok(Some(item));
            }
            return Err(e);
        }
        if let Some(item) = self.inbox.pop_front() {
            cdbg!(
                "[{}] tick -> inbox item after pump (seq_tx={} seq_rx={})",
                self.tag,
                self.seq_tx,
                self.seq_rx
            );
            return Ok(Some(item));
        }
        if self.last_rx.elapsed() > Duration::from_secs(8) {
            return Err("connection timed out".into());
        }
        Ok(None)
    }

    /// Mark the pump closed.
    pub fn close(&mut self) {
        self.closed = true;
    }

    /// Compute a TLS exporter over the control connection.
    pub fn export(&mut self, label: &[u8], context: &[u8]) -> Result<[u8; EXPORTER_LEN], TlsError> {
        self.tls.export(label, context)
    }

    /// Switch the control socket's read timeout.
    pub fn set_read_timeout(&self, timeout: Duration) {
        self.tls.set_read_timeout(Some(timeout));
    }

    /// Tear down the current underlying socket (used when a resumed control
    /// connection replaces an old one).
    pub fn shutdown_socket(&self) {
        let _ = self.tls.socket().shutdown(std::net::Shutdown::Both);
    }

    /// Replace the underlying TLS stream after a successful resume. Resets
    /// all buffering, epoch and sequence expectations for the new connection.
    pub fn replace_tls(&mut self, tls: TlsConn, epoch: u32, seq_tx: u32, seq_rx: u32) {
        self.shutdown_socket();
        self.tls = tls;
        self.read_buf.clear();
        self.inbox.clear();
        self.epoch = epoch;
        self.seq_tx = seq_tx;
        self.seq_rx = seq_rx;
        self.last_rx = Instant::now();
        self.last_tx = Instant::now();
        self.closed = false;
        let _ = self
            .tls
            .socket()
            .set_read_timeout(Some(Duration::from_millis(50)));
        let _ = self
            .tls
            .socket()
            .set_write_timeout(Some(Duration::from_secs(5)));
    }

    /// Shut down and drop the current socket, keeping the queue receiver.
    pub fn drop_socket(&mut self) {
        self.shutdown_socket();
    }
}

/// Write a single raw envelope on an un-pumped TLS stream (ResumeAuth,
/// ResumeAck and pre-pump GoAway replies, doc 06 §10.3).
pub fn write_raw_envelope(
    tls: &mut TlsConn,
    epoch: u32,
    seq: u32,
    body: msg::envelope::Body,
) -> Result<(), String> {
    let env = msg::Envelope {
        protocol_version: PROTOCOL_VERSION,
        epoch,
        seq,
        body: Some(body),
    };
    let frame = encode_envelope(&env).map_err(|e| format!("encode envelope: {e}"))?;
    tls.write_all(&frame)
        .map_err(|e| format!("envelope write: {e}"))?;
    tls.flush().map_err(|e| format!("envelope flush: {e}"))?;
    Ok(())
}

/// Send a pre-pump GoAway on a candidate connection (e.g. rejected resume).
pub fn write_raw_goaway(tls: &mut TlsConn, epoch: u32, code: u32) -> Result<(), String> {
    let _ = tls.socket().set_write_timeout(Some(Duration::from_secs(2)));
    write_raw_envelope(
        tls,
        epoch,
        0,
        msg::envelope::Body::GoAway(msg::GoAway { code }),
    )
}

/// Helper for HMAC-SHA-256 (used by data auth).
pub fn hmac_sha256(key: &[u8], parts: &[&[u8]]) -> [u8; 32] {
    use hmac::{Hmac, Mac};
    use sha2::Sha256;
    let mut mac = Hmac::<Sha256>::new_from_slice(key).expect("HMAC accepts any key length");
    for p in parts {
        mac.update(p);
    }
    mac.finalize().into_bytes().into()
}

/// Constant-time byte comparison.
pub fn ct_eq(a: &[u8], b: &[u8]) -> bool {
    use subtle::ConstantTimeEq;
    a.len() == b.len() && bool::from(a.ct_eq(b))
}

/// Compute the server certificate pin of a freshly generated cert (re-export).
pub fn cert_digest(cert: &liora_crypto::tls::TlsCert) -> [u8; SPKI_HASH_LEN] {
    cert.spki_sha256
}
