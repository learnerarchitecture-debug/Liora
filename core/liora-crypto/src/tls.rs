//! TLS 1.3 profile (doc 06 Â§3; doc 05 Â§4.2; ADR-0005).
//!
//! - TLS 1.3 only; `rustls` with the `aws-lc-rs` provider.
//! - The **only** enabled key-exchange group is `X25519MLKEM768` (hybrid
//!   X25519 + ML-KEM-768). A peer that cannot negotiate it fails the
//!   handshake.
//! - Cipher suites restricted to `TLS_AES_256_GCM_SHA384` and
//!   `TLS_CHACHA20_POLY1305_SHA256`.
//! - No TLS 1.2, no 0-RTT/early data, no session resumption, no client
//!   certificates.
//! - The server certificate is a fresh in-memory self-signed certificate per
//!   offer/listener/session. The client replaces PKI chain/name validation
//!   with an exact **SPKI SHA-256 pin** (QR, data channel) or records the
//!   observed SPKI hash for transcript binding (CODE mode). CertificateVerify
//!   signatures and handshake integrity are still verified by rustls using the
//!   provider's signature algorithms.
//! - Exporters (doc 06 Â§3.2) are exposed through [`export_client`] and
//!   [`export_server`].
//!
//! The fixed `ServerName` is `liora.invalid`; there is no SNI routing and no
//! real domain (doc 06 Â§3.1).

use std::sync::{Arc, Mutex};

use rcgen::CertifiedKey;
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::WebPkiSupportedAlgorithms;
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer, ServerName, UnixTime};
use rustls::{
    ClientConfig, ClientConnection, DigitallySignedStruct, Error as RustlsError, ServerConfig,
    ServerConnection, SignatureScheme,
};
use sha2::{Digest, Sha256};
use x509_parser::prelude::FromDer;

use crate::{ALPN_CTRL, EXPORTER_LEN, SPKI_HASH_LEN, TLS_SERVER_NAME};

/// Build the restricted TLS 1.3 provider: only X25519MLKEM768 and the two
/// permitted cipher suites (doc 06 Â§3.1).
pub fn provider() -> Arc<rustls::crypto::CryptoProvider> {
    let mut provider = rustls::crypto::aws_lc_rs::default_provider();
    provider.cipher_suites.retain(|cs| {
        matches!(
            cs.suite(),
            rustls::CipherSuite::TLS13_AES_256_GCM_SHA384
                | rustls::CipherSuite::TLS13_CHACHA20_POLY1305_SHA256
        )
    });
    provider.kx_groups = vec![rustls::crypto::aws_lc_rs::kx_group::X25519MLKEM768];
    Arc::new(provider)
}

/// Errors from the TLS profile and certificate handling.
#[derive(Debug)]
pub enum TlsError {
    /// Certificate generation failed.
    Rcgen(rcgen::Error),
    /// rustls configuration or handshake error.
    Rustls(RustlsError),
    /// I/O error.
    Io(std::io::Error),
    /// The peer certificate could not be parsed.
    CertificateEncoding,
    /// The peer certificate's SPKI did not match the expected pin.
    SpkiMismatch,
    /// The peer did not present a certificate (impossible in TLS 1.3 server auth).
    NoPeerCertificate,
    /// The exporter output length was not 32 bytes.
    ExporterLength,
}

impl From<rcgen::Error> for TlsError {
    fn from(e: rcgen::Error) -> Self {
        TlsError::Rcgen(e)
    }
}

impl From<RustlsError> for TlsError {
    fn from(e: RustlsError) -> Self {
        TlsError::Rustls(e)
    }
}

impl From<std::io::Error> for TlsError {
    fn from(e: std::io::Error) -> Self {
        TlsError::Io(e)
    }
}

impl std::fmt::Display for TlsError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            TlsError::Rcgen(e) => write!(f, "certificate generation failed: {e}"),
            TlsError::Rustls(e) => write!(f, "tls error: {e}"),
            TlsError::Io(e) => write!(f, "tls i/o error: {e}"),
            TlsError::CertificateEncoding => write!(f, "malformed peer certificate"),
            TlsError::SpkiMismatch => write!(f, "peer certificate SPKI pin mismatch"),
            TlsError::NoPeerCertificate => write!(f, "peer presented no certificate"),
            TlsError::ExporterLength => write!(f, "unexpected exporter output length"),
        }
    }
}

impl std::error::Error for TlsError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            TlsError::Rcgen(e) => Some(e),
            TlsError::Rustls(e) => Some(e),
            TlsError::Io(e) => Some(e),
            _ => None,
        }
    }
}

/// An ephemeral self-signed TLS identity kept only in memory (doc 06 Â§3.1).
#[derive(Clone)]
pub struct TlsCert {
    /// DER certificate chain (one self-signed certificate).
    pub chain: Vec<CertificateDer<'static>>,
    /// PKCS#8 private key DER.
    pub key_pkcs8: Vec<u8>,
    /// SHA-256 over `DER(SubjectPublicKeyInfo)`.
    pub spki_sha256: [u8; SPKI_HASH_LEN],
}

impl std::fmt::Debug for TlsCert {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TlsCert")
            .field("spki_sha256", &self.spki_sha256)
            .finish_non_exhaustive()
    }
}

/// Generate a fresh ephemeral certificate/key in memory. The certificate is
/// never persisted (doc 06 Â§3.1).
pub fn generate_ephemeral_cert() -> Result<TlsCert, TlsError> {
    let CertifiedKey { cert, key_pair } =
        rcgen::generate_simple_self_signed(vec![TLS_SERVER_NAME.to_string()])?;
    let spki = key_pair.public_key_der();
    let spki_sha256: [u8; SPKI_HASH_LEN] = Sha256::digest(&spki).into();
    Ok(TlsCert {
        chain: vec![cert.der().clone()],
        key_pkcs8: key_pair.serialize_der(),
        spki_sha256,
    })
}

/// SHA-256 over the DER-encoded `SubjectPublicKeyInfo` of an X.509 certificate
/// (doc 06 Â§3.2).
pub fn spki_sha256(cert_der: &[u8]) -> Result<[u8; SPKI_HASH_LEN], TlsError> {
    let (_, cert) = x509_parser::certificate::X509Certificate::from_der(cert_der)
        .map_err(|_| TlsError::CertificateEncoding)?;
    Ok(Sha256::digest(cert.tbs_certificate.subject_pki.raw).into())
}

/// Build a server config for one ephemeral certificate and ALPN protocol.
pub fn server_config(cert: &TlsCert, alpn: &[u8]) -> Result<Arc<ServerConfig>, TlsError> {
    server_config_alpns(cert, &[alpn])
}

/// Build a server config that accepts any of the listed ALPN protocols (used
/// by the receiver's data listener, which also accepts resume control
/// connections on `liora-ctrl/1` per doc 06 §10.3).
pub fn server_config_alpns(cert: &TlsCert, alpns: &[&[u8]]) -> Result<Arc<ServerConfig>, TlsError> {
    let key = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(cert.key_pkcs8.clone()));
    let mut config = ServerConfig::builder_with_provider(provider())
        .with_protocol_versions(&[&rustls::version::TLS13])?
        .with_no_client_auth()
        .with_single_cert(cert.chain.clone(), key)?;
    config.alpn_protocols = alpns.iter().map(|a| a.to_vec()).collect();
    Ok(Arc::new(config))
}

/// Observed peer SPKI hash, filled by the verifier during the handshake.
pub type ObservedSpki = Arc<Mutex<Option<[u8; SPKI_HASH_LEN]>>>;

fn new_observed() -> ObservedSpki {
    Arc::new(Mutex::new(None))
}

/// Build a client config. `pin = Some(hash)` enforces an exact SPKI pin (QR
/// and data channels); `pin = None` accepts the certificate but records its
/// observed hash for transcript binding (CODE mode). In both cases the
/// CertificateVerify signature is still verified.
pub fn client_config(
    pin: Option<[u8; SPKI_HASH_LEN]>,
    alpn: &[u8],
) -> Result<(Arc<ClientConfig>, ObservedSpki), TlsError> {
    let observed = new_observed();
    let verifier = Arc::new(PinningVerifier {
        expected: pin,
        observed: observed.clone(),
        algs: provider().signature_verification_algorithms,
    });
    let mut config = ClientConfig::builder_with_provider(provider())
        .with_protocol_versions(&[&rustls::version::TLS13])?
        .dangerous()
        .with_custom_certificate_verifier(verifier)
        .with_no_client_auth();
    config.alpn_protocols = vec![alpn.to_vec()];
    Ok((Arc::new(config), observed))
}

/// The fixed server name used for every Liora TLS handshake.
pub fn server_name() -> ServerName<'static> {
    ServerName::try_from(TLS_SERVER_NAME).expect("liora.invalid is a valid DNS name")
}

/// Start a client connection (control by default; pass [`ALPN_CTRL`] or
/// [`ALPN_DATA`] to [`client_config`]).
pub fn client_connection(config: Arc<ClientConfig>) -> Result<ClientConnection, TlsError> {
    Ok(ClientConnection::new(config, server_name())?)
}

/// Start a server connection from a configured listener.
pub fn server_connection(config: Arc<ServerConfig>) -> Result<ServerConnection, TlsError> {
    Ok(ServerConnection::new(config)?)
}

fn exporter<T: AsMut<[u8]>>(
    out: T,
    label: &[u8],
    context: &[u8],
    f: impl FnOnce(T, &[u8], Option<&[u8]>) -> Result<T, RustlsError>,
) -> Result<[u8; EXPORTER_LEN], TlsError> {
    let mut out = f(out, label, Some(context))?;
    let bytes = out.as_mut();
    if bytes.len() != EXPORTER_LEN {
        return Err(TlsError::ExporterLength);
    }
    let mut result = [0u8; EXPORTER_LEN];
    result.copy_from_slice(bytes);
    Ok(result)
}

/// TLS exporter on a client connection (doc 06 Â§3.2).
pub fn export_client(
    conn: &mut ClientConnection,
    label: &[u8],
    context: &[u8],
) -> Result<[u8; EXPORTER_LEN], TlsError> {
    exporter([0u8; EXPORTER_LEN], label, context, |out, label, ctx| {
        conn.export_keying_material(out, label, ctx)
    })
}

/// TLS exporter on a server connection (doc 06 Â§3.2).
pub fn export_server(
    conn: &mut ServerConnection,
    label: &[u8],
    context: &[u8],
) -> Result<[u8; EXPORTER_LEN], TlsError> {
    exporter([0u8; EXPORTER_LEN], label, context, |out, label, ctx| {
        conn.export_keying_material(out, label, ctx)
    })
}

/// SPKI hash observed during the handshake (CODE-mode transcript binding).
pub fn observed_spki(observed: &ObservedSpki) -> Option<[u8; SPKI_HASH_LEN]> {
    *observed.lock().expect("observed SPKI mutex poisoned")
}

/// Custom verifier: exact SPKI pin or record-on-first-use, while delegating
/// TLS 1.3 CertificateVerify signature checks to rustls/aws-lc-rs.
#[derive(Debug)]
struct PinningVerifier {
    expected: Option<[u8; SPKI_HASH_LEN]>,
    observed: ObservedSpki,
    algs: WebPkiSupportedAlgorithms,
}

impl ServerCertVerifier for PinningVerifier {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, RustlsError> {
        let hash = spki_sha256(end_entity.as_ref())
            .map_err(|_| RustlsError::InvalidCertificate(rustls::CertificateError::BadEncoding))?;
        if let Some(expected) = self.expected {
            if !crate::transcript::ct_eq(&hash, &expected) {
                return Err(RustlsError::InvalidCertificate(
                    rustls::CertificateError::ApplicationVerificationFailure,
                ));
            }
        }
        *self.observed.lock().expect("observed SPKI mutex poisoned") = Some(hash);
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, RustlsError> {
        // TLS 1.2 is disabled, but the trait requires the method.
        rustls::crypto::verify_tls12_signature(message, cert, dss, &self.algs)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, RustlsError> {
        rustls::crypto::verify_tls13_signature(message, cert, dss, &self.algs)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.algs.supported_schemes()
    }
}

/// ALPN used by the default control listener (re-exported for callers that
/// only import this module).
pub const CONTROL_ALPN: &[u8] = ALPN_CTRL;

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::{TcpListener, TcpStream};
    use std::thread;

    type HandshakePairResult = Result<
        (
            [u8; EXPORTER_LEN],
            [u8; EXPORTER_LEN],
            ObservedSpki,
            [u8; SPKI_HASH_LEN],
        ),
        TlsError,
    >;

    fn handshake_pair(pin: Option<[u8; SPKI_HASH_LEN]>) -> HandshakePairResult {
        let cert = generate_ephemeral_cert()?;
        let cert_hash = cert.spki_sha256;
        let server_cfg = server_config(&cert, ALPN_CTRL)?;
        let (client_cfg, observed) = client_config(pin, ALPN_CTRL)?;

        let listener = TcpListener::bind("127.0.0.1:0")?;
        let addr = listener.local_addr()?;
        let server = thread::spawn(move || -> Result<[u8; EXPORTER_LEN], TlsError> {
            let (sock, _) = listener.accept()?;
            let mut conn = rustls::StreamOwned::new(server_connection(server_cfg)?, sock);
            let mut buf = [0u8; 4];
            conn.read_exact(&mut buf)?;
            assert_eq!(&buf, b"ping");
            conn.write_all(b"pong")?;
            conn.flush()?;
            export_server(&mut conn.conn, crate::EXPORTER_LABEL_BIND, b"liora/1test")
        });

        let sock = TcpStream::connect(addr)?;
        let mut conn = rustls::StreamOwned::new(client_connection(client_cfg)?, sock);
        conn.write_all(b"ping")?;
        conn.flush()?;
        let mut buf = [0u8; 4];
        conn.read_exact(&mut buf)?;
        assert_eq!(&buf, b"pong");
        let client_exp = export_client(&mut conn.conn, crate::EXPORTER_LABEL_BIND, b"liora/1test")?;
        let server_exp = server.join().expect("server thread panicked")?;
        Ok((client_exp, server_exp, observed, cert_hash))
    }

    #[test]
    fn tls13_hybrid_handshake_and_exporter_match() {
        let (client_exp, server_exp, observed, cert_hash) = handshake_pair(None).unwrap();
        assert_eq!(client_exp, server_exp);
        assert_eq!(client_exp.len(), EXPORTER_LEN);
        assert_eq!(observed_spki(&observed), Some(cert_hash));
    }

    #[test]
    fn spki_pin_mismatch_fails() {
        let wrong = [0xAAu8; SPKI_HASH_LEN];
        assert!(handshake_pair(Some(wrong)).is_err());
    }

    #[test]
    fn spki_pin_match_succeeds() {
        // The pin is derived from the same ephemeral cert the server uses.
        let cert = generate_ephemeral_cert().unwrap();
        let (a, b, observed) = {
            // Reuse the cert by building a one-off handshake around it.
            let server_cfg = server_config(&cert, ALPN_CTRL).unwrap();
            let (client_cfg, observed) = client_config(Some(cert.spki_sha256), ALPN_CTRL).unwrap();
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let addr = listener.local_addr().unwrap();
            let server = thread::spawn(move || -> Result<[u8; EXPORTER_LEN], TlsError> {
                let (sock, _) = listener.accept()?;
                let mut conn = rustls::StreamOwned::new(server_connection(server_cfg)?, sock);
                let mut buf = [0u8; 4];
                conn.read_exact(&mut buf)?;
                conn.write_all(b"pong")?;
                conn.flush()?;
                export_server(&mut conn.conn, crate::EXPORTER_LABEL_BIND, b"liora/1test")
            });
            let sock = TcpStream::connect(addr).unwrap();
            let mut conn = rustls::StreamOwned::new(client_connection(client_cfg).unwrap(), sock);
            conn.write_all(b"ping").unwrap();
            conn.flush().unwrap();
            let mut buf = [0u8; 4];
            conn.read_exact(&mut buf).unwrap();
            let client_exp =
                export_client(&mut conn.conn, crate::EXPORTER_LABEL_BIND, b"liora/1test").unwrap();
            let server_exp = server.join().unwrap().unwrap();
            (client_exp, server_exp, observed)
        };
        assert_eq!(a, b);
        assert_eq!(observed_spki(&observed), Some(cert.spki_sha256));
    }

    #[test]
    fn spki_hash_is_der_spki_digest() {
        let cert = generate_ephemeral_cert().unwrap();
        let h = spki_sha256(cert.chain[0].as_ref()).unwrap();
        assert_eq!(h, cert.spki_sha256);
        assert_eq!(h.len(), 32);
    }
}
