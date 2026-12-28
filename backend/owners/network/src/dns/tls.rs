// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Shared TLS trust anchors for outbound HTTP clients.
//!
//! The platform chain builder on Windows performs synchronous online
//! revocation retrieval. Loading the installed roots once and letting rustls
//! verify certificates without network retrieval keeps requests pollable and
//! cancellable on the desktop runtime.

use std::sync::{Arc, LazyLock};
use std::time::Duration;

use axlauncher_network_spi::FetchError;
use reqwest::{Certificate, ClientBuilder};
use rustls::{ClientConfig, RootCertStore};

pub(crate) struct TrustAnchors {
    pub(crate) certificates: Arc<[Certificate]>,
    pub(crate) roots: Arc<RootCertStore>,
}

static ANCHORS: LazyLock<Result<TrustAnchors, String>> = LazyLock::new(load);

pub(crate) fn anchors() -> Result<&'static TrustAnchors, FetchError> {
    ANCHORS
        .as_ref()
        .map_err(|error| FetchError::Fatal(error.clone()))
}

pub(crate) fn builder(builder: ClientBuilder) -> Result<ClientBuilder, FetchError> {
    Ok(with_certificates(builder, &anchors()?.certificates))
}

pub(crate) fn doh_upstream(timeout: Duration) -> Result<ClientBuilder, FetchError> {
    let client = reqwest::Client::builder()
        .no_proxy()
        .https_only(true)
        .redirect(reqwest::redirect::Policy::none())
        .timeout(timeout);
    builder(client)
}

pub(super) fn with_certificates(
    builder: ClientBuilder,
    certificates: &[Certificate],
) -> ClientBuilder {
    builder.tls_certs_only(certificates.iter().cloned())
}

pub(crate) fn handshake_config() -> Result<ClientConfig, FetchError> {
    handshake_config_with_roots((*anchors()?.roots).clone())
}

pub(super) fn handshake_config_with_roots(
    roots: RootCertStore,
) -> Result<ClientConfig, FetchError> {
    let builder = ClientConfig::builder_with_provider(Arc::new(
        rustls::crypto::aws_lc_rs::default_provider(),
    ))
    .with_safe_default_protocol_versions()
    .map_err(|error| FetchError::Fatal(error.to_string()))?;
    Ok(builder.with_root_certificates(roots).with_no_client_auth())
}

fn load() -> Result<TrustAnchors, String> {
    let loaded = rustls_native_certs::load_native_certs();
    if !loaded.errors.is_empty() {
        tracing::warn!(
            errors = loaded.errors.len(),
            "Some platform root certificates could not be loaded"
        );
    }
    let mut roots = RootCertStore::empty();
    let mut certificates = Vec::with_capacity(loaded.certs.len());
    for cert in loaded.certs {
        if let Err(error) = roots.add(cert.clone()) {
            tracing::debug!(%error, "Ignoring unusable platform root certificate");
            continue;
        }
        match Certificate::from_der(cert.as_ref()) {
            Ok(certificate) => certificates.push(certificate),
            Err(error) => {
                tracing::debug!(%error, "Ignoring platform root certificate rejected by HTTP client");
            }
        }
    }
    if certificates.is_empty() || roots.is_empty() {
        return Err("No usable platform root certificates are installed.".into());
    }
    Ok(TrustAnchors {
        certificates: certificates.into(),
        roots: Arc::new(roots),
    })
}

#[cfg(test)]
#[path = "../../../../../tests/backend/owners/network/src/tls.rs"]
mod tests;
