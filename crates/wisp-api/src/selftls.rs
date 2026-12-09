//! A BYOC sandbox's own TLS (ADR-0192 §3.3.3), for a provider whose edge doesn't terminate TLS (a Fargate task's
//! public IP): `wisp serve` with `WISP_SANDBOX_SELF_TLS=1` makes a P-256 key and a self-signed certificate in memory,
//! serves TLS 1.3 with them, and prints the certificate's pin once (`WISP_SANDBOX_TLS_PIN=sha256:<hex>`). The host
//! reads the pin from the provider's authenticated logs and trusts exactly that certificate. The key never leaves
//! this process: not on disk, not in an env var, not in a log.

use std::str::FromStr as _;
use std::sync::Arc;
use std::time::Duration;

use sha2::{Digest as _, Sha256};
use tokio_rustls::TlsAcceptor;
use tokio_rustls::rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
use x509_cert::builder::{Builder as _, CertificateBuilder, Profile};
use x509_cert::der::Encode as _;

/// The line `wisp serve` prints, before its pin.
pub const PIN_LINE: &str = "WISP_SANDBOX_TLS_PIN=";

/// The certificate's lifetime as written in it. The host's pinned check ignores it (a long task never outlives its
/// certificate); a box lives hours.
const VALID: Duration = Duration::from_secs(10 * 365 * 24 * 3600);

/// A sandbox's TLS: what accepts its connections, and its certificate's pin.
#[derive(Clone)]
pub struct SelfTls {
    pub acceptor: TlsAcceptor,
    /// `sha256:<64 hex>` of the certificate's DER
    pub pin: String,
}

impl std::fmt::Debug for SelfTls {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SelfTls").field("pin", &self.pin).finish_non_exhaustive()
    }
}

/// `sha256:<hex>` of a certificate's DER: what the host compares.
pub fn pin_of(der: &[u8]) -> String {
    format!("sha256:{}", crate::auth::hex(&Sha256::digest(der)))
}

fn key() -> p256::ecdsa::SigningKey {
    // a scalar of 32 random bytes is valid but for a 2^-128 chance: then another
    loop {
        if let Ok(k) = p256::ecdsa::SigningKey::from_slice(&rand::random::<[u8; 32]>()) {
            return k;
        }
    }
}

/// A new key and certificate, ready to serve. `Err`: what failed, in words (nothing secret).
pub fn generate() -> Result<SelfTls, String> {
    use p256::pkcs8::EncodePrivateKey as _;
    let key = key();
    let spki = x509_cert::spki::SubjectPublicKeyInfoOwned::from_key(*key.verifying_key()).map_err(|e| format!("public key: {e}"))?;
    let subject = x509_cert::name::Name::from_str("CN=wisp-sandbox").map_err(|e| format!("subject: {e}"))?;
    let validity = x509_cert::time::Validity::from_now(VALID).map_err(|e| format!("validity: {e}"))?;
    let serial = x509_cert::serial_number::SerialNumber::from(u32::from_be_bytes(rand::random::<[u8; 4]>()) | 1);
    let cert = CertificateBuilder::new(Profile::Root, serial, validity, subject, spki, &key)
        .map_err(|e| format!("certificate: {e}"))?
        .build::<p256::ecdsa::DerSignature>()
        .map_err(|e| format!("certificate: {e}"))?;
    let der = cert.to_der().map_err(|e| format!("certificate: {e}"))?;
    let pkcs8 = key.to_pkcs8_der().map_err(|e| format!("key: {e}"))?;
    let provider = Arc::new(tokio_rustls::rustls::crypto::aws_lc_rs::default_provider());
    let mut cfg = tokio_rustls::rustls::ServerConfig::builder_with_provider(provider)
        .with_protocol_versions(&[&tokio_rustls::rustls::version::TLS13])
        .map_err(|e| format!("tls: {e}"))?
        .with_no_client_auth()
        .with_single_cert(
            vec![CertificateDer::from(der.clone())],
            PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(pkcs8.as_bytes().to_vec())),
        )
        .map_err(|e| format!("tls: {e}"))?;
    cfg.alpn_protocols = vec![b"http/1.1".to_vec()];
    Ok(SelfTls { acceptor: TlsAcceptor::from(Arc::new(cfg)), pin: pin_of(&der) })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_box_gets_its_own_certificate_and_pin() {
        let (a, b) = (generate().unwrap_or_else(|e| panic!("{e}")), generate().unwrap_or_else(|e| panic!("{e}")));
        assert!(a.pin.starts_with("sha256:") && a.pin.len() == 71, "{}", a.pin);
        assert_ne!(a.pin, b.pin);
        assert!(!format!("{a:?}").contains("PRIVATE"));
    }
}
