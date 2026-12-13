//! Auth-server TLS trust for saved server profiles (kuluu-next-ybj).
//!
//! Server contract: private servers present self-signed certificates — LSB's are X.509 v1,
//! which webpki will not parse — so trust is a SHA-256 certificate pin rather
//! than a CA chain. The pin is either supplied from the profile's saved trust
//! record or taken on first use. Handshake signatures are always verified
//! against the certificate's SubjectPublicKeyInfo, so a server must prove it
//! holds the pinned certificate's private key.

use std::sync::{Arc, Mutex};

use rustls::{
    client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier},
    crypto::WebPkiSupportedAlgorithms,
    pki_types::{CertificateDer, ServerName, SubjectPublicKeyInfoDer, UnixTime},
    DigitallySignedStruct, SignatureScheme,
};
use sha2::{Digest, Sha256};

/// How the verifier decides which certificate to trust.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Trust {
    /// No saved pin: the first certificate seen is pinned for this client.
    FirstUse,
    /// The certificate must match this pin.
    Pinned([u8; 32]),
    /// The saved pin is malformed; every certificate is rejected.
    InvalidSaved,
}

#[derive(Debug)]
pub struct TofuVerifier {
    trust: Mutex<Trust>,
}

impl TofuVerifier {
    pub fn new() -> Arc<Self> {
        Self::with_trust(Trust::FirstUse)
    }

    /// Requires the certificate with this SHA-256 fingerprint.
    pub fn pinned(fingerprint: [u8; 32]) -> Arc<Self> {
        Self::with_trust(Trust::Pinned(fingerprint))
    }

    /// Applies a saved trust record: `None` trusts on first use, a valid
    /// 64-digit hex fingerprint pins, and anything else rejects every
    /// certificate rather than silently falling back to first use.
    pub fn from_saved_pin(saved: Option<&str>) -> Arc<Self> {
        Self::with_trust(match saved {
            None => Trust::FirstUse,
            Some(hex_pin) => match parse_fingerprint(hex_pin) {
                Some(pin) => Trust::Pinned(pin),
                None => Trust::InvalidSaved,
            },
        })
    }

    fn with_trust(trust: Trust) -> Arc<Self> {
        Arc::new(Self {
            trust: Mutex::new(trust),
        })
    }

    /// The pinned certificate's fingerprint, once known.
    pub fn fingerprint_hex(&self) -> Option<String> {
        match *self.trust.lock().ok()? {
            Trust::Pinned(fp) => Some(hex::encode(fp)),
            Trust::FirstUse | Trust::InvalidSaved => None,
        }
    }
}

pub fn parse_fingerprint(hex_pin: &str) -> Option<[u8; 32]> {
    hex::decode(hex_pin.trim()).ok()?.try_into().ok()
}

impl ServerCertVerifier for TofuVerifier {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        // Without a parseable key the handshake signature cannot be checked.
        certificate_spki(end_entity.as_ref()).ok_or_else(|| {
            rustls::Error::General("server certificate has no readable public key".into())
        })?;
        let fp: [u8; 32] = Sha256::digest(end_entity.as_ref()).into();
        let mut trust = self.trust.lock().expect("tofu mutex poisoned");
        match *trust {
            Trust::FirstUse => {
                *trust = Trust::Pinned(fp);
                Ok(ServerCertVerified::assertion())
            }
            Trust::Pinned(pin) if pin == fp => Ok(ServerCertVerified::assertion()),
            Trust::Pinned(pin) => Err(rustls::Error::General(format!(
                "server certificate changed: saved pin {}, server presented {}. \
                 Remove this server's cert_sha256 from launcher.json only if you trust the new certificate",
                hex::encode(pin),
                hex::encode(fp)
            ))),
            Trust::InvalidSaved => Err(rustls::Error::General(
                "this server's saved cert_sha256 is not a 64-digit hex SHA-256 fingerprint".into(),
            )),
        }
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        verify_tls12_with_spki(message, &spki_of(cert)?, dss, algorithms())
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls13_signature_with_raw_key(
            message,
            &spki_of(cert)?,
            dss,
            algorithms(),
        )
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        algorithms().supported_schemes()
    }
}

fn algorithms() -> &'static WebPkiSupportedAlgorithms {
    static ALGORITHMS: std::sync::OnceLock<WebPkiSupportedAlgorithms> = std::sync::OnceLock::new();
    ALGORITHMS
        .get_or_init(|| rustls::crypto::ring::default_provider().signature_verification_algorithms)
}

fn spki_of<'a>(cert: &'a CertificateDer<'_>) -> Result<SubjectPublicKeyInfoDer<'a>, rustls::Error> {
    certificate_spki(cert.as_ref())
        .map(SubjectPublicKeyInfoDer::from)
        .ok_or_else(|| {
            rustls::Error::General("server certificate has no readable public key".into())
        })
}

/// rustls verifies TLS 1.2 signatures only through webpki's end-entity parser,
/// which rejects X.509 v1. This mirrors `rustls::crypto::verify_tls12_signature`
/// against the raw key instead: try each algorithm the scheme maps to.
fn verify_tls12_with_spki(
    message: &[u8],
    spki: &SubjectPublicKeyInfoDer<'_>,
    dss: &DigitallySignedStruct,
    algorithms: &WebPkiSupportedAlgorithms,
) -> Result<HandshakeSignatureValid, rustls::Error> {
    let bad_signature =
        || rustls::Error::InvalidCertificate(rustls::CertificateError::BadSignature);
    let candidates = algorithms
        .mapping
        .iter()
        .find(|(scheme, _)| *scheme == dss.scheme)
        .map(|(_, algs)| *algs)
        .ok_or(rustls::Error::PeerMisbehaved(
            rustls::PeerMisbehaved::SignedHandshakeWithUnadvertisedSigScheme,
        ))?;
    let key = webpki::RawPublicKeyEntity::try_from(spki).map_err(|_| bad_signature())?;
    for alg in candidates {
        match key.verify_signature(*alg, message, dss.signature()) {
            Ok(()) => return Ok(HandshakeSignatureValid::assertion()),
            Err(webpki::Error::UnsupportedSignatureAlgorithmForPublicKeyContext(_)) => continue,
            Err(_) => return Err(bad_signature()),
        }
    }
    Err(bad_signature())
}

/// The DER SubjectPublicKeyInfo (tag and length included) of an X.509 v1 or
/// v3 certificate.
pub fn certificate_spki(cert: &[u8]) -> Option<&[u8]> {
    const SEQUENCE: u8 = 0x30;
    const INTEGER: u8 = 0x02;
    const EXPLICIT_VERSION: u8 = 0xA0;

    let (certificate, _) = der_content(cert, SEQUENCE)?;
    let (mut tbs, _) = der_content(certificate, SEQUENCE)?;
    if tbs.first() == Some(&EXPLICIT_VERSION) {
        tbs = der_skip(tbs, EXPLICIT_VERSION)?;
    }
    tbs = der_skip(tbs, INTEGER)?; // serialNumber
    for _signature_issuer_validity_subject in 0..4 {
        tbs = der_skip(tbs, SEQUENCE)?;
    }
    let (_, rest) = der_content(tbs, SEQUENCE)?;
    Some(&tbs[..tbs.len() - rest.len()])
}

/// Splits one DER element with `tag` into its content and the bytes after it.
fn der_content(input: &[u8], tag: u8) -> Option<(&[u8], &[u8])> {
    let (&found, rest) = input.split_first()?;
    if found != tag {
        return None;
    }
    let (&first, rest) = rest.split_first()?;
    let (len, rest) = match first {
        0x00..=0x7F => (usize::from(first), rest),
        0x81..=0x84 => {
            let n = usize::from(first & 0x7F);
            if rest.len() < n {
                return None;
            }
            let len = rest[..n]
                .iter()
                .fold(0usize, |acc, &b| (acc << 8) | usize::from(b));
            (len, &rest[n..])
        }
        _ => return None,
    };
    (rest.len() >= len).then(|| rest.split_at(len))
}

fn der_skip(input: &[u8], tag: u8) -> Option<&[u8]> {
    der_content(input, tag).map(|(_, rest)| rest)
}

pub fn make_client_config(verifier: Arc<TofuVerifier>) -> Arc<rustls::ClientConfig> {
    let config = rustls::ClientConfig::builder_with_provider(Arc::new(
        rustls::crypto::ring::default_provider(),
    ))
    .with_safe_default_protocol_versions()
    .expect("TLS versions")
    .dangerous()
    .with_custom_certificate_verifier(verifier)
    .with_no_client_auth();
    Arc::new(config)
}

#[cfg(test)]
mod tests {
    use super::*;

    // X.509 v1 self-signed fixtures from LibreSSL `x509 -req -signkey`, like
    // LSB's login.cert. Each .sig signs msg.bin with the matching key.
    const MSG: &[u8] = include_bytes!("../testdata/tls/msg.bin");
    const EC_CERT: &[u8] = include_bytes!("../testdata/tls/ec.der");
    const EC_SPKI: &[u8] = include_bytes!("../testdata/tls/ec.spki");
    const EC_SIG: &[u8] = include_bytes!("../testdata/tls/ec.sig");
    const RSA_CERT: &[u8] = include_bytes!("../testdata/tls/rsa.der");
    const RSA_SPKI: &[u8] = include_bytes!("../testdata/tls/rsa.spki");
    const RSA_PSS_SIG: &[u8] = include_bytes!("../testdata/tls/rsa_pss.sig");

    fn epoch() -> UnixTime {
        UnixTime::since_unix_epoch(std::time::Duration::ZERO)
    }

    fn verify_cert(v: &TofuVerifier, cert: &[u8]) -> Result<ServerCertVerified, rustls::Error> {
        let name = ServerName::try_from("127.0.0.1").unwrap();
        v.verify_server_cert(&CertificateDer::from(cert), &[], &name, &[], epoch())
    }

    fn dss(scheme: SignatureScheme, sig: &[u8]) -> DigitallySignedStruct {
        // DigitallySignedStruct has no public constructor; decode the TLS
        // wire form: u16 scheme, u16 length, signature.
        use rustls::internal::msgs::codec::{Codec, Reader};
        let mut wire = u16::from(scheme).to_be_bytes().to_vec();
        wire.extend_from_slice(&(sig.len() as u16).to_be_bytes());
        wire.extend_from_slice(sig);
        DigitallySignedStruct::read(&mut Reader::init(&wire)).unwrap()
    }

    #[test]
    fn spki_extraction_matches_openssl_for_v1_certificates() {
        assert_eq!(certificate_spki(EC_CERT), Some(EC_SPKI));
        assert_eq!(certificate_spki(RSA_CERT), Some(RSA_SPKI));
        assert_eq!(certificate_spki(&EC_CERT[..EC_CERT.len() / 2]), None);
        assert_eq!(certificate_spki(&[0x30, 0x00]), None);
    }

    #[test]
    fn handshake_signatures_are_checked_against_the_certificate_key() {
        let v = TofuVerifier::new();
        let cases = [
            (EC_CERT, SignatureScheme::ECDSA_NISTP256_SHA256, EC_SIG),
            (RSA_CERT, SignatureScheme::RSA_PSS_SHA256, RSA_PSS_SIG),
        ];
        for (cert, scheme, sig) in cases {
            let cert = CertificateDer::from(cert);
            let good = dss(scheme, sig);
            assert!(
                v.verify_tls12_signature(MSG, &cert, &good).is_ok(),
                "{scheme:?}"
            );
            assert!(
                v.verify_tls13_signature(MSG, &cert, &good).is_ok(),
                "{scheme:?}"
            );

            let mut tampered = sig.to_vec();
            let last = tampered.len() - 1;
            tampered[last] ^= 1;
            let bad = dss(scheme, &tampered);
            assert!(
                v.verify_tls12_signature(MSG, &cert, &bad).is_err(),
                "{scheme:?}"
            );
            assert!(
                v.verify_tls13_signature(MSG, &cert, &bad).is_err(),
                "{scheme:?}"
            );
            assert!(v.verify_tls12_signature(b"other", &cert, &good).is_err());
        }
        // A signature from the other certificate's key is rejected.
        let wrong_key = dss(SignatureScheme::ECDSA_NISTP256_SHA256, EC_SIG);
        let rsa = CertificateDer::from(RSA_CERT);
        assert!(v.verify_tls12_signature(MSG, &rsa, &wrong_key).is_err());
        assert!(v.verify_tls13_signature(MSG, &rsa, &wrong_key).is_err());
    }

    #[test]
    fn first_use_pins_and_later_changes_are_rejected() {
        let v = TofuVerifier::new();
        assert_eq!(v.fingerprint_hex(), None);
        assert!(verify_cert(&v, EC_CERT).is_ok());
        let pinned = v.fingerprint_hex().unwrap();
        assert_eq!(pinned, hex::encode(Sha256::digest(EC_CERT)));
        assert!(verify_cert(&v, EC_CERT).is_ok());
        let err = verify_cert(&v, RSA_CERT).unwrap_err().to_string();
        assert!(err.contains(&pinned), "{err}");
        assert_eq!(
            v.fingerprint_hex(),
            Some(pinned),
            "a mismatch never re-pins"
        );
    }

    #[test]
    fn saved_pins_are_enforced_and_malformed_pins_reject_everything() {
        let ec_pin = hex::encode(Sha256::digest(EC_CERT));
        let v = TofuVerifier::from_saved_pin(Some(&ec_pin));
        assert!(
            verify_cert(&v, RSA_CERT).is_err(),
            "saved pin is not first use"
        );
        assert!(verify_cert(&v, EC_CERT).is_ok());

        let v = TofuVerifier::from_saved_pin(Some("not-hex"));
        assert!(verify_cert(&v, EC_CERT).is_err());
        assert!(verify_cert(&v, RSA_CERT).is_err());
        assert_eq!(v.fingerprint_hex(), None);

        let v = TofuVerifier::from_saved_pin(None);
        assert!(verify_cert(&v, RSA_CERT).is_ok());
    }

    #[test]
    fn unparseable_certificates_are_rejected_before_pinning() {
        let v = TofuVerifier::new();
        assert!(verify_cert(&v, &[1, 2, 3]).is_err());
        assert_eq!(v.fingerprint_hex(), None);
    }
}
