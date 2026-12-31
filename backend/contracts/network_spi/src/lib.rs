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

pub trait Network {
    fn fetch(&self, url: &str) -> impl Future<Output = Result<Vec<u8>, FetchError>>;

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
    const TRY_COLD_RACE: fn() -> Option<Box<dyn Send>> = || Some(Box::new(()));
    const DOWNLOAD_EVENT: fn(&Self, DownloadEvent) = |_, _| {};
    fn preconnect(&self, _url: &str, _protocol: DownloadProtocol) -> impl Future<Output = bool> {
        async { false }
    }
    fn download_estimate(&self, _url: &str) -> Estimate {
        Estimate::default()
    }
    fn observe_download(&self, _url: &str, _sample: DownloadObservation) {}

    fn download_host(&self, _host: &str) -> DownloadHost {
        DownloadHost {
            kind: HostKind::Other,
            limit: std::num::NonZeroUsize::MAX,
        }
    }

    fn open_attempt<E: From<FetchError>>(
        &self,
        url: &str,
        protocol: DownloadProtocol,
        range: Option<RangeRequest<'_>>,
        generation: &std::sync::OnceLock<u64>,
        admission: impl Future<Output = Result<(), E>>,
    ) -> impl Future<Output = Result<DownloadResponse<impl DownloadBody>, E>> {
        async move {
            admission.await?;
            generation.get_or_init(|| 0);
            self.open_download(url, protocol, range)
                .await
                .map_err(E::from)
        }
    }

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

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FetchError {
    Transport {
        kind: TransportFailure,
        detail: String,
    },
    Retryable(String),
    HttpRetryable {
        status: u16,
        retry_after: Option<Duration>,
    },
    Fatal(String),
    Rejected {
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
