//! Transport contracts for metadata, incremental downloads and authentication.

#![forbid(unsafe_code)]

use std::time::Duration;

pub mod auth;
mod sources;
mod transfer;

pub use sources::{
    DownloadCandidate, DownloadObservation, Estimate, FetchKind, Gate, Role, ServiceHost, Tier,
};
pub use transfer::{
    ByteRange, DownloadBody, DownloadEtag, DownloadProtocol, DownloadRepresentation,
    DownloadResponse, RangeRequest, ResponseRange,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DownloadEvent {
    HedgeStarted,
    HedgeWon,
    Rescue,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HostKind {
    Mojang,
    ContentCdn,
    Mcim,
    Other,
}

#[derive(Debug, Clone, Copy)]
pub struct DownloadHost {
    pub kind: HostKind,
    pub limit: std::num::NonZeroUsize,
}

/// Fetches bytes over the network.
pub trait Network {
    /// Resolves a URL's body.
    fn fetch(&self, url: &str) -> impl Future<Output = Result<Vec<u8>, FetchError>>;

    /// Fetches a resource and lets the caller accept or reject each candidate response.
    fn fetch_with<T, E>(
        &self,
        url: &str,
        _kind: FetchKind,
        accept: impl Fn(Result<Vec<u8>, FetchError>) -> Result<T, E>,
    ) -> impl Future<Output = Result<T, E>> {
        async move { accept(self.fetch(url).await) }
    }

    fn download_candidates(
        &self,
        originals: &[&str],
        _trusted: bool,
        _size_hint: Option<u64>,
    ) -> Vec<DownloadCandidate> {
        originals
            .iter()
            .map(|url| DownloadCandidate::from(*url))
            .collect()
    }
    /// Keep this lease until the speculative request finishes.
    const TRY_COLD_RACE: fn() -> Option<Box<dyn Send>> = || Some(Box::new(()));
    const DOWNLOAD_EVENT: fn(&Self, DownloadEvent) = |_, _| {};
    /// Warms the file pool without fetching the artifact. Only a warm origin can win a race.
    fn preconnect(&self, _url: &str, _protocol: DownloadProtocol) -> impl Future<Output = bool> {
        async { false }
    }
    fn download_estimate(&self, _url: &str) -> Estimate {
        Estimate::default()
    }
    fn observe_download(&self, _url: &str, _sample: DownloadObservation) {}

    /// Caps active file requests to a host, including requests using byte ranges.
    fn download_host(&self, _host: &str) -> DownloadHost {
        DownloadHost {
            kind: HostKind::Other,
            limit: std::num::NonZeroUsize::MAX,
        }
    }

    /// The HTTP/1 file client can overlap a new connection's handshake with
    /// admission. Providers without a connection hook wait before dispatch.
    fn prepare_http1<T, E>(
        &self,
        admission: impl Future<Output = Result<(), E>>,
        request: impl Future<Output = T>,
    ) -> impl Future<Output = Result<T, E>> {
        async move {
            admission.await?;
            Ok(request.await)
        }
    }

    /// Publish the circuit generation only once the request is admitted.
    fn open_attempt(
        &self,
        url: &str,
        protocol: DownloadProtocol,
        range: Option<RangeRequest<'_>>,
        generation: Option<&std::sync::OnceLock<u64>>,
    ) -> impl Future<Output = Result<DownloadResponse<impl DownloadBody>, FetchError>> {
        if let Some(sent) = generation {
            sent.get_or_init(|| 0);
        }
        self.open_download(url, protocol, range)
    }

    /// Opens a file transfer. Providers that only fetch bodies may return a full response.
    fn open_download(
        &self,
        url: &str,
        _protocol: DownloadProtocol,
        _range: Option<RangeRequest<'_>>,
    ) -> impl Future<Output = Result<DownloadResponse<impl DownloadBody>, FetchError>> {
        async move {
            let body = bytes::Bytes::from(self.fetch(url).await?);
            Ok(DownloadResponse {
                length: Some(body.len() as u64),
                range: None,
                representation: None,
                body: Some(body),
            })
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Connect,
    Response,
    Body,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransportFailure {
    Dns,
    Connect,
    Tls,
    Reset,
    Timeout(Phase),
    Protocol,
}

/// Why a fetch failed, reduced to what a caller can act on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FetchError {
    Transport {
        kind: TransportFailure,
        detail: String,
    },
    /// Worth retrying: a timeout, a 5xx, a dropped connection.
    Retryable(String),
    /// A temporary HTTP failure with an optional server-supplied minimum delay.
    HttpRetryable {
        status: u16,
        retry_after: Option<Duration>,
    },
    /// Not worth retrying: a malformed URL, no transport configured.
    Fatal(String),
    /// The server rejected the request and may have supplied an explanation.
    ///
    /// The body is kept because an API can put meaning in it: a version that
    /// does not exist and a request the server rejected can both arrive as a
    /// 4xx, and only the body tells them apart. Dropping it would leave a
    /// caller unable to say which happened.
    Rejected {
        /// The HTTP status the server answered with.
        status: u16,
        body: Vec<u8>,
    },
}

impl FetchError {
    pub fn is_retryable(&self) -> bool {
        matches!(
            self,
            Self::Transport { .. } | Self::Retryable(_) | Self::HttpRetryable { .. }
        )
    }
}
impl std::fmt::Display for FetchError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Transport { detail: reason, .. } | Self::Retryable(reason) => {
                write!(formatter, "retryable: {reason}")
            }
            Self::HttpRetryable { status, .. } => write!(formatter, "HTTP {status}"),
            Self::Fatal(reason) => formatter.write_str(reason),
            Self::Rejected { status, body } if body.is_empty() => {
                write!(formatter, "HTTP {status}")
            }
            Self::Rejected { status, body } => {
                write!(formatter, "HTTP {status}: {}", body_excerpt(body))
            }
        }
    }
}

impl std::error::Error for FetchError {}

const BODY_EXCERPT_LEN: usize = 200;

fn body_excerpt(body: &[u8]) -> String {
    let text = String::from_utf8_lossy(body);
    let trimmed = text.trim();
    let mut excerpt: String = trimmed.chars().take(BODY_EXCERPT_LEN).collect();
    if trimmed.chars().count() > BODY_EXCERPT_LEN {
        excerpt.push('…');
    }
    excerpt
}

#[cfg(test)]
#[path = "../../../../tests/backend/contracts/network_spi/src/lib.rs"]
mod tests;
