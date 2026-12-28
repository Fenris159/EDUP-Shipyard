use std::time::Duration;

/// Follows no redirect and takes every status as an answer: what they mean is for the caller to say.
pub(crate) fn agent(timeout: Duration, https_only: bool) -> ureq::Agent {
    #[expect(
        deprecated,
        reason = "ring keeps the MinGW build small without an external CMake toolchain."
    )]
    let tls = ureq::tls::TlsConfig::builder()
        .unversioned_rustls_crypto_provider(rustls::crypto::ring::default_provider().into())
        .build();
    ureq::Agent::config_builder()
        .tls_config(tls)
        .proxy(None)
        .user_agent(concat!("EDCD-EDUPShipyard-", env!("CARGO_PKG_VERSION")))
        .timeout_global(Some(timeout))
        .max_redirects(0)
        .http_status_as_error(false)
        .https_only(https_only)
        .build()
        .into()
}
