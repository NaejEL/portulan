//! TLS: the two trust modes of the policy (ADR 0029, ADR 0038).
//!
//! * `pin`: the SHA-256 of the end-entity certificate must equal the pinned value. No
//!   chain, no host name, no dates. The signature of the handshake is still verified
//!   against the public key of that certificate, so a replay of the pinned certificate
//!   without its private key fails.
//! * `public_roots`: ordinary validation (chain, dates, host name) against the roots of
//!   a PEM file.
//!
//! The crypto provider is `ring` only.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use rustls::client::WebPkiServerVerifier;
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::{
    CryptoProvider, WebPkiSupportedAlgorithms, verify_tls12_signature, verify_tls13_signature,
};
use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::{
    CertificateError, ClientConfig, DigitallySignedStruct, Error, RootCertStore, SignatureScheme,
};

use crate::util;

/// The crypto provider: `ring`, chosen by the maintainer (Q1: rustls and ring, no
/// aws-lc-rs).
///
/// rustls 0.23.49 deprecates `ring::default_provider` because that provider offers no
/// post-quantum key exchange. The only other way to a `ring` provider is to assemble one
/// by hand from the signature algorithms of `rustls-webpki`, which would add a direct
/// dependency and code for no gain here: the executor reads appliances and public
/// destinations over classic TLS 1.2 and 1.3. The deprecation is accepted in this one
/// function.
#[allow(deprecated)]
pub fn provider() -> Arc<CryptoProvider> {
    Arc::new(rustls::crypto::ring::default_provider())
}

fn builder(
    p: Arc<CryptoProvider>,
) -> Result<rustls::ConfigBuilder<ClientConfig, rustls::WantsVerifier>, String> {
    ClientConfig::builder_with_provider(p)
        .with_safe_default_protocol_versions()
        .map_err(|e| e.to_string())
}

/// A verifier for a certificate known by its fingerprint.
#[derive(Debug)]
struct PinVerifier {
    pin: [u8; 32],
    algs: WebPkiSupportedAlgorithms,
    mismatch: Arc<AtomicBool>,
}

impl ServerCertVerifier for PinVerifier {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, Error> {
        if util::sha256(end_entity.as_ref()) == self.pin {
            Ok(ServerCertVerified::assertion())
        } else {
            self.mismatch.store(true, Ordering::SeqCst);
            Err(Error::InvalidCertificate(
                CertificateError::ApplicationVerificationFailure,
            ))
        }
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        verify_tls12_signature(message, cert, dss, &self.algs)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        verify_tls13_signature(message, cert, dss, &self.algs)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.algs.supported_schemes()
    }
}

fn finish(builder: rustls::ConfigBuilder<ClientConfig, rustls::client::WantsClientCert>) -> Arc<ClientConfig> {
    let mut config = builder.with_no_client_auth();
    // One request per connection: nothing is kept between two requests.
    config.resumption = rustls::client::Resumption::disabled();
    Arc::new(config)
}

/// A client configuration for a pinned target. `mismatch` is set when the certificate
/// does not match the pin.
pub fn pin_config(pin: [u8; 32], mismatch: Arc<AtomicBool>) -> Result<Arc<ClientConfig>, String> {
    let p = provider();
    let verifier = Arc::new(PinVerifier {
        pin,
        algs: p.signature_verification_algorithms,
        mismatch,
    });
    let b = builder(p)?
        .dangerous()
        .with_custom_certificate_verifier(verifier);
    Ok(finish(b))
}

/// A client configuration for a target validated against public roots.
pub fn roots_config(verifier: Arc<WebPkiServerVerifier>) -> Result<Arc<ClientConfig>, String> {
    let b = builder(provider())?.with_webpki_verifier(verifier);
    Ok(finish(b))
}

/// Reads the root file and builds the verifier. A file that holds no usable
/// certificate is an error (ADR 0038: no roots, no `public_roots` target).
pub fn load_roots(path: &str) -> Result<Arc<WebPkiServerVerifier>, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("public_roots_file: {}", e.kind()))?;
    let certs: Vec<CertificateDer<'static>> = CertificateDer::pem_slice_iter(&bytes)
        .map_while(Result::ok)
        .collect();
    let mut store = RootCertStore::empty();
    let (valid, _invalid) = store.add_parsable_certificates(certs);
    if valid == 0 {
        return Err("public_roots_file holds no usable certificate".to_string());
    }
    WebPkiServerVerifier::builder_with_provider(Arc::new(store), provider())
        .build()
        .map_err(|e| e.to_string())
}
