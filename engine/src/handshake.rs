// SPDX-License-Identifier: MIT
//! How OpenTofu and the plugin find each other – go-plugin's handshake: OpenTofu starts the program with a few
//! variables in its environment; the program listens on a local socket and prints one line that says where. With
//! `PLUGIN_CLIENT_CERT` both sides prove with TLS that they are the two that spoke here.

use std::{fmt::Debug, sync::Arc};

use kernoid_codec::{base64, x509::pem};
use kernoid_crypt::pki::issue::{Algorithm, KeyPair, Params};
use rustls::{
    DigitallySignedStruct, DistinguishedName, ServerConfig, SignatureScheme,
    client::danger::HandshakeSignatureValid,
    crypto::{CryptoProvider, aws_lc_rs, verify_tls13_signature},
    pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer, UnixTime},
    server::danger::{ClientCertVerified, ClientCertVerifier},
};

/// Both are fixed by the protocol: they keep people from starting a plugin by hand, and are no secret.
const COOKIE: (&str, &str) =
    ("TF_PLUGIN_MAGIC_COOKIE", "d602bf8f470bc67ca7faa0386276bbdd4330efaf76d1a219cb4d6991ca9872b2");

pub(crate) const PROTOCOL: u32 = 6;

/// What OpenTofu asks for.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Request {
    pub client_certificate: Option<Vec<u8>>,
    /// Where the socket goes instead of the system's temporary directory.
    pub socket_dir: Option<String>,
    /// The ports to choose from where there are no Unix sockets; 0 to 0 for any.
    pub ports: (u16, u16),
    /// Whether it asks for several connections in one, which go-plugin offers and this does not.
    pub multiplex: bool,
}

/// Reads the environment, or says why the program does not start.
pub(crate) fn request(variable: impl Fn(&str) -> Option<String>) -> Result<Request, String> {
    let variable = |name: &str| variable(name).filter(|value| !value.is_empty());
    if variable(COOKIE.0).as_deref() != Some(COOKIE.1) {
        return Err("This program is a provider for OpenTofu, which starts it when a configuration needs it.\n\
                    It does nothing when started by hand."
            .into());
    }
    if let Some(versions) = variable("PLUGIN_PROTOCOL_VERSIONS")
        && !versions.split(',').any(|version| version.trim().parse() == Ok(PROTOCOL))
    {
        return Err(format!(
            "This provider speaks version {PROTOCOL} of the plugin protocol; the program that started it offers \
             {versions}. OpenTofu speaks it in every version."
        ));
    }
    let client_certificate = match variable("PLUGIN_CLIENT_CERT") {
        Some(text) => Some(
            pem::decode(text.as_bytes(), "CERTIFICATE")
                .ok_or("PLUGIN_CLIENT_CERT is not a certificate; the provider does not go on without it.")?,
        ),
        None => None,
    };
    let port = |name: &str| match variable(name) {
        Some(port) => port.parse().map_err(|_| format!("{name} is not a port.")),
        None => Ok(0),
    };
    let ports = (port("PLUGIN_MIN_PORT")?, port("PLUGIN_MAX_PORT")?);
    if ports.0 > ports.1 {
        return Err("PLUGIN_MIN_PORT is greater than PLUGIN_MAX_PORT.".into());
    }
    Ok(Request {
        client_certificate,
        socket_dir: variable("PLUGIN_UNIX_SOCKET_DIR"),
        ports,
        multiplex: variable("PLUGIN_MULTIPLEX_GRPC").is_some(),
    })
}

/// The line on stdout: go-plugin's version, the protocol's, the network, the address, gRPC, and the certificate.
pub(crate) fn line(network: &str, address: &str, certificate: Option<&[u8]>, multiplex: bool) -> String {
    let certificate = certificate.map(|der| base64::STANDARD_NO_PAD.encode(der)).unwrap_or_default();
    // Only who asks for the seventh part understands it.
    let multiplex = if multiplex { "|false" } else { "" };
    format!("1|{PROTOCOL}|{network}|{address}|grpc|{certificate}{multiplex}")
}

/// TLS 1.3 with a certificate made for this run – its DER is the second part – that lets in only `client`.
pub(crate) fn tls(client: Vec<u8>) -> Result<(ServerConfig, Vec<u8>), String> {
    let failed = |what: &'static str| move |error: &dyn std::fmt::Display| format!("{what}: {error}");
    let key = KeyPair::generate(Algorithm::EcdsaP256).map_err(|e| failed("making a key")(&e))?;
    let certificate =
        Params::new(["localhost"]).self_signed(&key).map_err(|e| failed("making a certificate")(&e))?.der().to_vec();
    let provider = Arc::new(aws_lc_rs::default_provider());
    let only = Arc::new(Only { client: client.into(), provider: provider.clone() });
    let mut config = ServerConfig::builder_with_provider(provider)
        .with_protocol_versions(&[&rustls::version::TLS13])
        .map_err(|e| failed("setting up TLS")(&e))?
        .with_client_cert_verifier(only)
        .with_single_cert(
            vec![CertificateDer::from(certificate.clone())],
            PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(key.pkcs8_der().to_vec())),
        )
        .map_err(|e| failed("setting up TLS")(&e))?;
    config.alpn_protocols = vec![b"h2".to_vec()];
    Ok((config, certificate))
}

/// Lets in the holder of one certificate: the one OpenTofu made for this run and named in the environment. There is no
/// chain to check – it signed itself – and nothing else to trust.
#[derive(Debug)]
struct Only {
    client: CertificateDer<'static>,
    provider: Arc<CryptoProvider>,
}

impl ClientCertVerifier for Only {
    fn root_hint_subjects(&self) -> &[DistinguishedName] {
        &[]
    }

    fn verify_client_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _now: UnixTime,
    ) -> Result<ClientCertVerified, rustls::Error> {
        if *end_entity == self.client {
            Ok(ClientCertVerified::assertion())
        } else {
            Err(rustls::CertificateError::ApplicationVerificationFailure.into())
        }
    }

    fn verify_tls12_signature(
        &self,
        _message: &[u8],
        _certificate: &CertificateDer<'_>,
        _signature: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        Err(rustls::Error::General("TLS 1.2 is not offered".into()))
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        certificate: &CertificateDer<'_>,
        signature: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        verify_tls13_signature(message, certificate, signature, &self.provider.signature_verification_algorithms)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.provider.signature_verification_algorithms.supported_schemes()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asked(variables: &[(&str, &str)]) -> Result<Request, String> {
        request(|name| variables.iter().rev().find(|(of, _)| *of == name).map(|(_, value)| value.to_string()))
    }

    #[test]
    fn who_may_start_it() {
        assert!(asked(&[]).unwrap_err().contains("by hand"));
        assert!(asked(&[(COOKIE.0, "other")]).unwrap_err().contains("by hand"));
        assert_eq!(asked(&[COOKIE]).unwrap(), Request::default());
        assert!(asked(&[COOKIE, ("PLUGIN_PROTOCOL_VERSIONS", "5,6")]).is_ok());
        assert!(asked(&[COOKIE, ("PLUGIN_PROTOCOL_VERSIONS", "4,5")]).unwrap_err().contains("version 6"));
        assert!(asked(&[COOKIE, ("PLUGIN_PROTOCOL_VERSIONS", "16")]).is_err());
        // A certificate that cannot be read never means going on without TLS.
        assert!(asked(&[COOKIE, ("PLUGIN_CLIENT_CERT", "x")]).is_err());
        assert!(asked(&[COOKIE, ("PLUGIN_MIN_PORT", "x")]).is_err());
        assert!(asked(&[COOKIE, ("PLUGIN_MIN_PORT", "2"), ("PLUGIN_MAX_PORT", "1")]).is_err());
        let all = asked(&[
            COOKIE,
            ("PLUGIN_MIN_PORT", "10000"),
            ("PLUGIN_MAX_PORT", "25000"),
            ("PLUGIN_UNIX_SOCKET_DIR", "/run/x"),
            ("PLUGIN_MULTIPLEX_GRPC", "true"),
        ]);
        let expected = Request {
            client_certificate: None,
            socket_dir: Some("/run/x".into()),
            ports: (10_000, 25_000),
            multiplex: true,
        };
        assert_eq!(all.unwrap(), expected);
    }

    #[test]
    fn the_line() {
        assert_eq!(line("unix", "/tmp/s", None, false), "1|6|unix|/tmp/s|grpc|");
        assert_eq!(line("tcp", "127.0.0.1:1", Some(&[0xfb, 0xff]), true), "1|6|tcp|127.0.0.1:1|grpc|+/8|false");
    }

    /// A certificate as go-plugin makes them for OpenTofu: signed by itself, and a CA.
    fn client() -> (KeyPair, Vec<u8>) {
        let key = KeyPair::generate(Algorithm::EcdsaP256).unwrap();
        let certificate = Params::ca("localhost").self_signed(&key).unwrap();
        (key, certificate.der().to_vec())
    }

    /// Whether a client with `identity` gets in where `expected` is; it checks the server's certificate as OpenTofu does.
    async fn gets_in(expected: &[u8], identity: Option<&(KeyPair, Vec<u8>)>) -> bool {
        let (server, certificate) = tls(expected.to_vec()).unwrap();
        let mut roots = rustls::RootCertStore::empty();
        roots.add(certificate.into()).unwrap();
        let client = rustls::ClientConfig::builder_with_provider(Arc::new(aws_lc_rs::default_provider()))
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_root_certificates(roots);
        let client = match identity {
            Some((key, certificate)) => {
                // Put together by hand: rustls itself would notice a key that is not the certificate's.
                let key = PrivateKeyDer::Pkcs8(key.pkcs8_der().to_vec().into());
                let key = aws_lc_rs::sign::any_supported_type(&key).unwrap();
                let certified = rustls::sign::CertifiedKey::new(vec![certificate.clone().into()], key);
                client.with_client_cert_resolver(Arc::new(rustls::sign::SingleCertAndKey::from(certified)))
            }
            None => client.with_no_client_auth(),
        };
        let (here, there) = tokio::io::duplex(1 << 16);
        let connector = tokio_rustls::TlsConnector::from(Arc::new(client));
        let (_, accepted) = tokio::join!(
            connector.connect("localhost".try_into().unwrap(), here),
            tokio_rustls::TlsAcceptor::from(Arc::new(server)).accept(there),
        );
        accepted.is_ok()
    }

    #[tokio::test]
    async fn only_who_started_it_gets_in() {
        let (host, other) = (client(), client());
        assert!(gets_in(&host.1, Some(&host)).await);
        assert!(!gets_in(&host.1, Some(&other)).await);
        assert!(!gets_in(&host.1, None).await);
        // The certificate alone – it is in the environment – is not enough without its key.
        let thief = (other.0, host.1.clone());
        assert!(!gets_in(&host.1, Some(&thief)).await);
    }
}
