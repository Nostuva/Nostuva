pub fn client_builder() -> reqwest::ClientBuilder {
    let builder = reqwest::Client::builder();
    #[cfg(target_os = "android")]
    let builder = builder.tls_certs_only(bundled_roots());
    builder
}

// reqwest's rustls verifier panics on Android unless rustls-platform-verifier is initialised over JNI, which nothing here does
#[cfg(target_os = "android")]
fn bundled_roots() -> Vec<reqwest::Certificate> {
    webpki_root_certs::TLS_SERVER_ROOT_CERTS
        .iter()
        .filter_map(|root| reqwest::Certificate::from_der(root.as_ref()).ok())
        .collect()
}
