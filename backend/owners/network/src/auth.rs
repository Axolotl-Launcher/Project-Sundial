// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::time::{Duration, Instant, SystemTime};

use axlauncher_network_spi::ServiceHost;
use axlauncher_network_spi::auth::{
    AuthNetwork, Body, Method, Request, Response, StreamResponse, TransportError,
};
use axlauncher_observability::{Metrics, metric, redact_url};
use futures::StreamExt;
use reqwest::dns::Resolve;
use reqwest::header::{
    ACCEPT, AUTHORIZATION, CONTENT_TYPE, HeaderMap, HeaderName, HeaderValue, RETRY_AFTER,
    USER_AGENT,
};
use tracing::Instrument;
use url::Url;

mod callback;
mod stream;
pub use callback::{BrowserCallback, CallbackError};

use self::stream::TrackedStream;

const TIMEOUT: Duration = Duration::from_secs(20);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
const MAX_BODY_BYTES: usize = 256 * 1024;
const MAX_KEYED_BODY_BYTES: usize = 8 * 1024 * 1024;

#[derive(Clone)]
pub struct AuthHttp {
    client: reqwest::Client,
    local_client: reqwest::Client,
    stream_client: reqwest::Client,
    fallen_proxy: Option<ServiceHost>,
}

impl AuthHttp {
    // no-trace: constructs shared HTTP clients; each request owns its trace span.
    pub fn desktop(dns: super::DnsResolution) -> Result<Self, TransportError> {
        let resolver: std::sync::Arc<dyn Resolve> = std::sync::Arc::new(
            super::dns::DohResolver::new(super::DohConfig::for_resolution(dns))
                .map_err(|_| TransportError::Unavailable)?,
        );
        let client =
            Self::build_desktop_client(std::sync::Arc::clone(&resolver), true, Some(TIMEOUT))?;
        let local_client =
            Self::build_desktop_client(std::sync::Arc::clone(&resolver), false, Some(TIMEOUT))?;
        let stream_client = Self::build_desktop_client(resolver, false, None)?;
        Ok(Self {
            client,
            local_client,
            stream_client,
            fallen_proxy: None,
        })
    }

    fn build_desktop_client(
        resolver: std::sync::Arc<dyn Resolve>,
        https_only: bool,
        timeout: Option<Duration>,
    ) -> Result<reqwest::Client, TransportError> {
        let mut builder = reqwest::Client::builder()
            .dns_resolver(resolver)
            .https_only(https_only)
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(CONNECT_TIMEOUT);
        if let Some(timeout) = timeout {
            builder = builder.timeout(timeout);
        }
        super::tls::builder(builder)
            .map_err(|_| TransportError::Unavailable)?
            .build()
            .map_err(|_| TransportError::Unavailable)
    }

    pub fn with_fallen_proxy(mut self, host: Option<ServiceHost>) -> Self {
        self.fallen_proxy = host;
        self
    }

    async fn send_to(&self, url: &str, request: Request<'_>) -> Result<Response, TransportError> {
        let api_key = request.api_key();
        let limit = request.response_limit().unwrap_or(if api_key.is_some() {
            MAX_KEYED_BODY_BYTES
        } else {
            MAX_BODY_BYTES
        });
        let client = if request.options.http_allowed {
            &self.local_client
        } else {
            &self.client
        };
        let timeout = request.timeout();
        let builder = client.request(request_method(&request), url);
        let (builder, _) = apply_request(builder, request, "application/json")?;
        let builder = if let Some(timeout) = timeout {
            builder.timeout(timeout)
        } else {
            builder
        };
        let response = super::metadata::send_api_request(builder, Some(TIMEOUT))
            .await
            .map_err(request_error)?;
        read_response(response, api_key.is_some(), limit).await
    }

    async fn send_stream_to(
        &self,
        url: &str,
        request: Request<'_>,
    ) -> Result<StreamResponse, TransportError> {
        validate_stream_url(url, request.options.http_allowed)?;
        let timeout = request.timeout().unwrap_or(TIMEOUT);
        let builder = self.stream_client.request(request_method(&request), url);
        let (builder, _) = apply_request(builder, request, "text/event-stream")?;
        let response = tokio::time::timeout(timeout, builder.send())
            .await
            .map_err(|_| TransportError::Timeout)?
            .map_err(request_error)?;
        let status = response.status().as_u16();
        let retry_after_seconds = if response.status().is_success() {
            None
        } else {
            retry_after_seconds(response.headers())
        };
        let body = response
            .bytes_stream()
            .map(|chunk| chunk.map_err(request_error))
            .boxed();
        Ok((status, retry_after_seconds, body))
    }
}

impl AuthNetwork for AuthHttp {
    async fn send(&self, request: Request<'_>) -> Result<Response, TransportError> {
        let started = Instant::now();
        let metrics = Metrics::global();
        metrics.counter(metric::NETWORK_REQUESTS).inc();
        let span = tracing::info_span!("network.auth", host = %redact_url(request.url));
        let result = self.send_inner(request).instrument(span).await;
        metrics
            .histogram(metric::NETWORK_DURATION)
            .observe(started.elapsed());
        if result.is_err() {
            metrics.counter(metric::NETWORK_FAILURES).inc();
        }
        result
    }

    async fn send_stream(&self, request: Request<'_>) -> Result<StreamResponse, TransportError> {
        let started = Instant::now();
        Metrics::global().counter(metric::NETWORK_REQUESTS).inc();
        let span = tracing::info_span!("network.auth", host = %redact_url(request.url));
        match self.send_stream_inner(request).instrument(span).await {
            Ok((status, retry_after_seconds, body)) => Ok((
                status,
                retry_after_seconds,
                TrackedStream::new(body, started).boxed(),
            )),
            Err(error) => {
                let metrics = Metrics::global();
                metrics
                    .histogram(metric::NETWORK_DURATION)
                    .observe(started.elapsed());
                metrics.counter(metric::NETWORK_FAILURES).inc();
                Err(error)
            }
        }
    }
}

impl AuthHttp {
    async fn send_inner(&self, request: Request<'_>) -> Result<Response, TransportError> {
        if let Some(host) = &self.fallen_proxy
            && let Some(url) = fallen_service_url(&request, host)
        {
            return self.send_to(url.as_str(), request).await;
        }
        self.send_to(request.url, request).await
    }

    async fn send_stream_inner(
        &self,
        request: Request<'_>,
    ) -> Result<StreamResponse, TransportError> {
        if let Some(host) = &self.fallen_proxy
            && let Some(url) = fallen_service_url(&request, host)
        {
            return self.send_stream_to(url.as_str(), request).await;
        }
        self.send_stream_to(request.url, request).await
    }
}

fn request_method(request: &Request<'_>) -> reqwest::Method {
    match request.method() {
        Method::Put => reqwest::Method::PUT,
        Method::Get => reqwest::Method::GET,
        Method::Post => reqwest::Method::POST,
        Method::Delete => reqwest::Method::DELETE,
    }
}

fn apply_request(
    builder: reqwest::RequestBuilder,
    request: Request<'_>,
    accept: &'static str,
) -> Result<(reqwest::RequestBuilder, bool), TransportError> {
    let keyed = request.api_key().is_some();
    let headers = request_headers(&request, accept)?;
    let mut builder = builder.headers(headers);
    if let Some(body) = request.into_body() {
        builder = attach_body(builder, body)?;
    }
    Ok((builder, keyed))
}

fn request_headers(
    request: &Request<'_>,
    accept: &'static str,
) -> Result<HeaderMap, TransportError> {
    let mut headers = HeaderMap::new();
    headers.insert(ACCEPT, HeaderValue::from_static(accept));
    headers.insert(
        USER_AGENT,
        HeaderValue::from_str(request.user_agent).map_err(|_| TransportError::InvalidResponse)?,
    );
    for &(name, value) in request.options.headers {
        let name =
            HeaderName::from_bytes(name.as_bytes()).map_err(|_| TransportError::InvalidResponse)?;
        if matches!(
            name.as_str(),
            "authorization"
                | "proxy-authorization"
                | "host"
                | "content-length"
                | "connection"
                | "transfer-encoding"
                | "content-type"
                | "x-api-key"
                | "cookie"
        ) {
            return Err(TransportError::InvalidResponse);
        }
        let mut value =
            HeaderValue::from_str(value).map_err(|_| TransportError::InvalidResponse)?;
        if sensitive_header(name.as_str()) {
            value.set_sensitive(true);
        }
        headers.insert(name, value);
    }
    if let Some(token) = request.bearer {
        let mut value = HeaderValue::from_str(&format!("Bearer {token}"))
            .map_err(|_| TransportError::InvalidResponse)?;
        value.set_sensitive(true);
        headers.insert(AUTHORIZATION, value);
    }
    if let Some(key) = request.api_key() {
        headers.insert("x-api-key", api_key_header(key.expose_secret())?);
    }
    Ok(headers)
}

fn sensitive_header(name: &str) -> bool {
    name.contains("auth") || name.contains("key") || name.contains("token") || name == "cookie"
}

fn validate_stream_url(url: &str, http_allowed: bool) -> Result<(), TransportError> {
    let parsed = Url::parse(url).map_err(|_| TransportError::InvalidResponse)?;
    match parsed.scheme() {
        "https" => Ok(()),
        "http" if http_allowed => Ok(()),
        _ => Err(TransportError::InvalidResponse),
    }
}

fn attach_body(
    builder: reqwest::RequestBuilder,
    body: Body,
) -> Result<reqwest::RequestBuilder, TransportError> {
    Ok(match body {
        Body::Form(text) => builder
            .header(CONTENT_TYPE, "application/x-www-form-urlencoded")
            .body(text),
        Body::Json(text) => builder.header(CONTENT_TYPE, "application/json").body(text),
        Body::Skin { png, slim } => {
            let file = reqwest::multipart::Part::bytes(png)
                .file_name("skin.png")
                .mime_str("image/png")
                .map_err(|_| TransportError::InvalidResponse)?;
            let form = reqwest::multipart::Form::new()
                .text("variant", if slim { "slim" } else { "classic" })
                .part("file", file);
            builder.multipart(form)
        }
        Body::GzipJson(text) => builder
            .header(CONTENT_TYPE, "application/json")
            .header("Content-Encoding", "gzip")
            .body(gzip_body(text.as_bytes())?),
    })
}

fn gzip_body(body: &[u8]) -> Result<Vec<u8>, TransportError> {
    use std::io::Write;
    let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    encoder
        .write_all(body)
        .map_err(|_| TransportError::InvalidResponse)?;
    encoder
        .finish()
        .map_err(|_| TransportError::InvalidResponse)
}

fn api_key_header(key: &str) -> Result<HeaderValue, TransportError> {
    let mut value = HeaderValue::from_str(key).map_err(|_| TransportError::InvalidResponse)?;
    value.set_sensitive(true);
    Ok(value)
}

fn fallen_service_url(request: &Request<'_>, host: &ServiceHost) -> Option<Url> {
    if !request.is_minecraft_service() {
        return None;
    }
    let mut url = Url::parse(request.url).ok()?;
    let supported = match url.path() {
        "/launcher/login" => request.method() == Method::Post,
        "/entitlements/license" | "/minecraft/profile" => request.method() == Method::Get,
        _ => false,
    };
    if !supported
        || url.scheme() != "https"
        || url.host_str() != Some("api.minecraftservices.com")
        || url.port().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return None;
    }
    url.set_host(Some(&format!("services.{}", host.as_ref())))
        .ok()?;
    Some(url)
}

fn request_error(error: reqwest::Error) -> TransportError {
    if error.is_timeout() {
        TransportError::Timeout
    } else {
        TransportError::Unavailable
    }
}

async fn read_response(
    mut response: reqwest::Response,
    keyed: bool,
    limit: usize,
) -> Result<Response, TransportError> {
    let status = response.status();
    let mut reply = Response::new(status.as_u16(), Vec::new());
    if !status.is_success() {
        reply.retry_after_seconds = retry_after_seconds(response.headers());
    }
    if keyed && !status.is_success() {
        return Ok(reply);
    }
    if response
        .content_length()
        .is_some_and(|length| length > limit as u64)
    {
        return Err(TransportError::InvalidResponse);
    }
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(request_error)? {
        if chunk.len() > limit - body.len() {
            return Err(TransportError::InvalidResponse);
        }
        body.extend_from_slice(&chunk);
    }
    reply.body = body;
    Ok(reply)
}

fn retry_after_seconds(headers: &reqwest::header::HeaderMap) -> Option<u32> {
    let value = headers.get(RETRY_AFTER)?.to_str().ok()?;
    let delay = super::transfer::retry_delay(value, SystemTime::now())?;
    let seconds = delay.as_secs() + u64::from(delay.subsec_nanos() != 0);
    Some(u32::try_from(seconds).unwrap_or(u32::MAX))
}

#[cfg(test)]
#[path = "../../../../tests/backend/owners/network/src/auth.rs"]
mod tests;
