//! Trusting exactly one certificate (ADR-0192 §3.3.3): a self-TLS sandbox's, by the pin its provider's authenticated
//! logs gave. The handshake's signatures are verified as usual (the box proves it holds the key); the chain, the
//! name and the dates are not (a self-signed certificate on an IP assigned at launch, kept as long as the task runs).
//! Its SHA-256 must equal the pin, compared in constant time.

use std::sync::Arc;

use rustls::DigitallySignedStruct;
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::{CryptoProvider, WebPkiSupportedAlgorithms};
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use sha2::Digest as _;
use subtle::ConstantTimeEq as _;

/// `sha256:<64 hex>` as 32 bytes.
pub fn parse(pin: &str) -> Option<[u8; 32]> {
    let h = pin.strip_prefix("sha256:")?;
    if h.len() != 64 {
        return None;
    }
    let mut out = [0u8; 32];
    for (i, b) in out.iter_mut().enumerate() {
        *b = u8::from_str_radix(h.get(i * 2..i * 2 + 2)?, 16).ok()?;
    }
    Some(out)
}

#[derive(Debug)]
struct Pinned {
    pin: [u8; 32],
    algs: WebPkiSupportedAlgorithms,
}

impl ServerCertVerifier for Pinned {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _name: &ServerName<'_>,
        _ocsp: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        let got: [u8; 32] = sha2::Sha256::digest(end_entity.as_ref()).into();
        if bool::from(got.ct_eq(&self.pin)) {
            Ok(ServerCertVerified::assertion())
        } else {
            Err(rustls::Error::General("this sandbox's certificate isn't the one its provider said".into()))
        }
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls12_signature(message, cert, dss, &self.algs)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls13_signature(message, cert, dss, &self.algs)
    }

    fn supported_verify_schemes(&self) -> Vec<rustls::SignatureScheme> {
        self.algs.supported_schemes()
    }
}

/// A TLS client config that accepts only the certificate `pin` names. `Err`: a pin that isn't one.
pub fn config(pin: &str) -> Result<rustls::ClientConfig, String> {
    let pin = parse(pin).ok_or_else(|| format!("{pin} isn't a sha256:<64 hex> certificate pin"))?;
    let provider: Arc<CryptoProvider> = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let algs = provider.signature_verification_algorithms;
    let mut cfg = rustls::ClientConfig::builder_with_provider(provider)
        .with_protocol_versions(&[&rustls::version::TLS13])
        .map_err(|e| e.to_string())?
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(Pinned { pin, algs }))
        .with_no_client_auth();
    cfg.alpn_protocols = vec![b"http/1.1".to_vec()];
    Ok(cfg)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pins_parse_strictly() {
        let p = format!("sha256:{}", "ab".repeat(32));
        assert_eq!(parse(&p), Some([0xab; 32]));
        for bad in ["", "sha256:", "sha1:00", &format!("sha256:{}", "zz".repeat(32)), &format!("sha256:{}", "ab".repeat(31))] {
            assert_eq!(parse(bad), None, "{bad}");
        }
        assert!(config("nope").is_err());
        assert!(config(&p).is_ok());
    }
}
