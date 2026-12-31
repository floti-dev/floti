//! A certificate for the TLS servers tests run on loopback, and what asks a
//! server there.

use std::sync::Arc;

use base64::Engine;

/// The certificate and key a TLS server answers with: made for tests
/// alone, for `localhost`, `127.0.0.1` and `::1`, and trusted by nobody.
const TEST_CERTIFICATE: &str = "MIIBrTCCAVSgAwIBAgIUdqwvF+A6llUw3ygLV9CSYqXqouUwCgYIKoZIzj0EAwIwFDESMBAGA1UEAwwJbG9jYWxob3N0MCAXDTI2MTAyODIxMzc1MVoYDzIxMjYxMDA0MjEzNzUxWjAUMRIwEAYDVQQDDAlsb2NhbGhvc3QwWTATBgcqhkjOPQIBBggqhkjOPQMBBwNCAAR3oGuHC4xv13/zyWQ258ppLuUSG1TRUmL+zoHUUUBD0sNaDX9N2B8H3C9I/+YDNMIdMx5CZLhY5yyZzplOZI9vo4GBMH8wHQYDVR0OBBYEFBrqaGkbPjg+vb356iNsSkaHF5dZMB8GA1UdIwQYMBaAFBrqaGkbPjg+vb356iNsSkaHF5dZMA8GA1UdEwEB/wQFMAMBAf8wLAYDVR0RBCUwI4IJbG9jYWxob3N0hwR/AAABhxAAAAAAAAAAAAAAAAAAAAABMAoGCCqGSM49BAMCA0cAMEQCIC0fcqh8rbQDQFhJYcBS10XdI2hpAHLos9HHx+/EQIXwAiAH2bNyUsfSLGILIapfn4BSR8u0BDqkoOoa0PbNNBQU4A==";
const TEST_CERTIFICATE_KEY: &str = "MIGHAgEAMBMGByqGSM49AgEGCCqGSM49AwEHBG0wawIBAQQgJTwtCnUhtynnwkU/bWri+eRCV89NMIoQds8YfoH5Ur6hRANCAAR3oGuHC4xv13/zyWQ258ppLuUSG1TRUmL+zoHUUUBD0sNaDX9N2B8H3C9I/+YDNMIdMx5CZLhY5yyZzplOZI9v";

/// How a test's TLS server on loopback answers.
pub fn tls_config() -> Arc<rustls::ServerConfig> {
    let decode = |text: &str| {
        base64::engine::general_purpose::STANDARD
            .decode(text)
            .unwrap()
    };
    let certificate = rustls::pki_types::CertificateDer::from(decode(TEST_CERTIFICATE));
    let key = rustls::pki_types::PrivateKeyDer::Pkcs8(rustls::pki_types::PrivatePkcs8KeyDer::from(
        decode(TEST_CERTIFICATE_KEY),
    ));
    let config = rustls::ServerConfig::builder_with_provider(Arc::new(
        rustls::crypto::ring::default_provider(),
    ))
    .with_safe_default_protocol_versions()
    .unwrap()
    .with_no_client_auth()
    .with_single_cert(vec![certificate], key)
    .unwrap();
    Arc::new(config)
}

/// What a test asks a server on loopback with, through no proxy.
pub fn http_client() -> reqwest::Client {
    // Every rustls client in the process uses ring; one installed stays.
    let _ = rustls::crypto::ring::default_provider().install_default();
    let client = reqwest::Client::builder().no_proxy().build();
    client.expect("a client")
}
