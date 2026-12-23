//! TLS for the sync server: the public roots, or a pinned certificate.
//!
//! A self-hosted backend on a home network often has no certificate a public
//! root would sign. Rather than let the user switch verification off, the
//! Developer section lets them pin the SHA-256 of the server's certificate:
//! a leaf whose digest equals the pin is accepted as it is, and any other
//! chain still has to pass the WebPKI roots. The pin applies to `server_url`
//! only; Supabase and blob storage keep the default verification.
//!
//! Both transports go through here, so the HTTP client and the WebSocket
//! cannot disagree about which server they trust.
//!
//! Every connection the app makes offers X25519MLKEM768 first, a key exchange
//! that recorded traffic cannot be opened from later with a quantum computer.
//! A server that does not know it takes plain X25519, or TLS 1.2.

use std::sync::Arc;

use parking_lot::Mutex;
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::client::WebPkiServerVerifier;
use rustls::crypto::CryptoProvider;
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::{ClientConfig, DigitallySignedStruct, Error, RootCertStore, SignatureScheme};
use sha2::{Digest, Sha256};

/// What a handshake showed about the server's certificate. Filled in by a
/// client built with [`observed_client`], so a connection test can tell the
/// user the fingerprint they would be pinning, and whether the public roots
/// would have accepted it.
#[derive(Debug, Default, Clone)]
pub struct Observed {
    pub leaf_sha256: Option<[u8; 32]>,
    pub trusted_by_roots: Option<bool>,
    pub matched_pin: bool,
}

#[derive(Debug)]
struct PinVerifier {
    pin: Option<[u8; 32]>,
    roots: Arc<WebPkiServerVerifier>,
    observed: Option<Arc<Mutex<Observed>>>,
}

impl ServerCertVerifier for PinVerifier {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        intermediates: &[CertificateDer<'_>],
        server_name: &ServerName<'_>,
        ocsp_response: &[u8],
        now: UnixTime,
    ) -> Result<ServerCertVerified, Error> {
        let digest: [u8; 32] = Sha256::digest(end_entity.as_ref()).into();
        let matched = self.pin.is_some_and(|pin| pin == digest);
        let by_roots = self
            .roots
            .verify_server_cert(end_entity, intermediates, server_name, ocsp_response, now);
        if let Some(observed) = &self.observed {
            let mut o = observed.lock();
            o.leaf_sha256 = Some(digest);
            o.trusted_by_roots = Some(by_roots.is_ok());
            o.matched_pin = matched;
        }
        if matched {
            return Ok(ServerCertVerified::assertion());
        }
        by_roots
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        self.roots.verify_tls12_signature(message, cert, dss)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        self.roots.verify_tls13_signature(message, cert, dss)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.roots.supported_verify_schemes()
    }
}

fn provider() -> CryptoProvider {
    rustls::crypto::aws_lc_rs::default_provider()
}

/// Make [`provider`] the one that every TLS client without a config of its own
/// uses: Supabase, file storage, the updater, the WebSocket. Call it before any
/// client exists. Two providers are compiled in, so rustls panics when it has to
/// choose, and `reqwest` falls back to the one without X25519MLKEM768.
pub fn install_default_provider() {
    // Fails only when one is installed already.
    let _ = provider().install_default();
}

fn config_with(
    pin: Option<[u8; 32]>,
    observed: Option<Arc<Mutex<Observed>>>,
) -> Arc<ClientConfig> {
    let provider = Arc::new(provider());
    let mut store = RootCertStore::empty();
    store.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    let roots = WebPkiServerVerifier::builder_with_provider(Arc::new(store), Arc::clone(&provider))
        .build()
        .expect("webpki roots");
    let config = ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .expect("rustls protocol versions")
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(PinVerifier {
            pin,
            roots,
            observed,
        }))
        .with_no_client_auth();
    Arc::new(config)
}

/// A `reqwest` client for the sync server. Without a pin this is the stock
/// client; with one, the pinned certificate is accepted alongside the roots.
pub fn http_client(timeout: std::time::Duration, pin: Option<[u8; 32]>) -> reqwest::Client {
    let builder = reqwest::Client::builder().timeout(timeout);
    let builder = match pin {
        Some(_) => builder.use_preconfigured_tls((*config_with(pin, None)).clone()),
        None => builder,
    };
    builder.build().expect("reqwest client")
}

/// A client that also records what the server presented. Used by the
/// connection test only: the verification outcome is the same as
/// [`http_client`] would give, it is just reported as well as enforced.
pub fn observed_client(
    timeout: std::time::Duration,
    pin: Option<[u8; 32]>,
) -> (reqwest::Client, Arc<Mutex<Observed>>) {
    let observed = Arc::new(Mutex::new(Observed::default()));
    let client = reqwest::Client::builder()
        .timeout(timeout)
        .use_preconfigured_tls((*config_with(pin, Some(Arc::clone(&observed)))).clone())
        .build()
        .expect("reqwest client");
    (client, observed)
}

/// The WebSocket connector for the sync server, `None` meaning the library's
/// default. Plain `ws://` ignores it either way.
pub fn ws_connector(pin: Option<[u8; 32]>) -> Option<tokio_tungstenite::Connector> {
    pin.map(|_| tokio_tungstenite::Connector::Rustls(config_with(pin, None)))
}

/// Connect to `host` and return the key exchange the two agreed on. Sends no
/// request. Uses whatever provider the process has installed.
#[cfg(test)]
pub(crate) fn negotiated_with(host: &str) -> rustls::NamedGroup {
    let mut store = RootCertStore::empty();
    store.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    let config = ClientConfig::builder().with_root_certificates(store).with_no_client_auth();
    let name = ServerName::try_from(host.to_string()).unwrap();
    let mut conn = rustls::ClientConnection::new(Arc::new(config), name).unwrap();
    let mut tcp = std::net::TcpStream::connect((host, 443)).unwrap();
    while conn.is_handshaking() {
        conn.complete_io(&mut tcp).unwrap();
    }
    conn.negotiated_key_exchange_group().unwrap().name()
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::{engine::general_purpose::STANDARD as B64, Engine as _};
    use rustls::{NamedGroup, ProtocolVersion, ServerConfig, ServerConnection};
    use std::io::{Read, Write};
    use std::time::Duration;

    /// A self-signed certificate for `localhost` and its key, made for these
    /// tests and used nowhere else.
    const TEST_CERT: &str =
    "MIIBkzCCATmgAwIBAgIUCyVCZdDycPnZ02e+ZOGAKTlc7tMwCgYIKoZIzj0EAwIwEzERMA8GA1UEAwwIdGxzLXRlc3\
     QwIBcNMjYxMjIzMTIxNTE1WhgPMjEyNjExMjkxMjE1MTVaMBMxETAPBgNVBAMMCHRscy10ZXN0MFkwEwYHKoZIzj0C\
     AQYIKoZIzj0DAQcDQgAEq9LRgfQy1cTVaLmRIQoaec2imQ1CGrNbBM641HqQgWc9Q3+RMWTIeLPVVKXz7EzX8d+Udr\
     MqtOvGCW9e6Uz34aNpMGcwHQYDVR0OBBYEFNATG+qkG3lDWEmA4j8Q1acDF4BsMB8GA1UdIwQYMBaAFNATG+qkG3lD\
     WEmA4j8Q1acDF4BsMA8GA1UdEwEB/wQFMAMBAf8wFAYDVR0RBA0wC4IJbG9jYWxob3N0MAoGCCqGSM49BAMCA0gAME\
     UCIQCZ8FZYiWuhjT4/fvBs9gmB7xQudGCK6UJmFwppyda1aAIgFRGK+DXShKa4pK62oAu580waRPuZRYLn0gQ8Oybo\
     Xo0=";
    const TEST_KEY: &str =
    "MIGHAgEAMBMGByqGSM49AgEGCCqGSM49AwEHBG0wawIBAQQgdNJ2DXgF1gxHjluY3vj/KCefPU+r+C3/RdlCI+A97e\
     yhRANCAASr0tGB9DLVxNVouZEhChp5zaKZDUIas1sEzrjUepCBZz1Df5ExZMh4s9VUpfPsTNfx35R2syq068YJb17p\
     TPfh";

    type Agreed = (NamedGroup, ProtocolVersion);

    /// A local server that takes one connection, and reports what was agreed.
    fn serve(
        provider: CryptoProvider,
        versions: &[&'static rustls::SupportedProtocolVersion],
    ) -> (u16, std::thread::JoinHandle<Agreed>) {
        let cert = CertificateDer::from(B64.decode(TEST_CERT).unwrap());
        let key = rustls::pki_types::PrivatePkcs8KeyDer::from(B64.decode(TEST_KEY).unwrap());
        let config = ServerConfig::builder_with_provider(Arc::new(provider))
            .with_protocol_versions(versions)
            .unwrap()
            .with_no_client_auth()
            .with_single_cert(vec![cert], key.into())
            .unwrap();
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = std::thread::spawn(move || {
            let (mut tcp, _) = listener.accept().unwrap();
            tcp.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
            let mut conn = ServerConnection::new(Arc::new(config)).unwrap();
            let mut tls = rustls::Stream::new(&mut conn, &mut tcp);
            let mut buf = [0u8; 2048];
            assert!(tls.read(&mut buf).unwrap() > 0);
            tls.write_all(b"HTTP/1.1 200 OK\r\ncontent-length: 2\r\nconnection: close\r\n\r\nok").unwrap();
            let group = conn.negotiated_key_exchange_group().unwrap().name();
            (group, conn.protocol_version().unwrap())
        });
        (port, server)
    }

    fn pin() -> [u8; 32] {
        Sha256::digest(B64.decode(TEST_CERT).unwrap()).into()
    }

    /// What the pinned client agrees on with such a server, having got an answer.
    fn agreed(provider: CryptoProvider, versions: &[&'static rustls::SupportedProtocolVersion]) -> Agreed {
        let (port, server) = serve(provider, versions);
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let body = rt.block_on(async {
            let client = http_client(Duration::from_secs(10), Some(pin()));
            client.get(format!("https://localhost:{port}/")).send().await.unwrap().text().await.unwrap()
        });
        assert_eq!(body, "ok");
        server.join().unwrap()
    }

    #[test]
    fn the_hybrid_key_exchange_is_offered_first_and_the_plain_one_still() {
        let config = config_with(None, None);
        let groups: Vec<NamedGroup> = config.crypto_provider().kx_groups.iter().map(|g| g.name()).collect();
        assert_eq!(groups[0], NamedGroup::X25519MLKEM768);
        assert!(groups.contains(&NamedGroup::X25519), "{groups:?}");
    }

    #[test]
    fn the_installed_default_is_the_same_provider() {
        install_default_provider();
        install_default_provider(); // a second call is harmless
        let names = |p: &CryptoProvider| p.kx_groups.iter().map(|g| g.name()).collect::<Vec<_>>();
        assert_eq!(names(CryptoProvider::get_default().unwrap()), names(&provider()));
    }

    #[test]
    fn a_server_picks_the_best_it_knows() {
        use rustls::version::{TLS12, TLS13};
        install_default_provider();
        assert_eq!(agreed(provider(), &[&TLS13]), (NamedGroup::X25519MLKEM768, ProtocolVersion::TLSv1_3));
        // ring stands in for an older server: it has no hybrid group.
        let ring = rustls::crypto::ring::default_provider;
        assert_eq!(agreed(ring(), &[&TLS13]), (NamedGroup::X25519, ProtocolVersion::TLSv1_3));
        assert_eq!(agreed(ring(), &[&TLS12]).1, ProtocolVersion::TLSv1_2);
    }

    /// Two providers are compiled in, and rustls panics if it is left to choose.
    #[test]
    fn clients_without_a_pin_offer_the_hybrid_key_exchange_too() {
        install_default_provider();
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        // Reads each client's first message, and hangs up.
        let server = std::thread::spawn(move || {
            [(); 2].map(|()| {
                let (mut tcp, _) = listener.accept().unwrap();
                let mut hello = rustls::server::Acceptor::default();
                loop {
                    hello.read_tls(&mut tcp).unwrap();
                    if let Some(accepted) = hello.accept().unwrap() {
                        return accepted.client_hello().named_groups().unwrap()[0];
                    }
                }
            })
        });
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        rt.block_on(async {
            let client = http_client(Duration::from_secs(10), None);
            assert!(client.get(format!("https://127.0.0.1:{port}/")).send().await.is_err());
            assert!(ws_connector(None).is_none() && ws_connector(Some(pin())).is_some());
            assert!(tokio_tungstenite::connect_async(format!("wss://localhost:{port}/")).await.is_err());
        });
        assert_eq!(server.join().unwrap(), [NamedGroup::X25519MLKEM768; 2]);
    }
}
