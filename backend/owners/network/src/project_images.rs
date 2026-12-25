// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Bounded retrieval of project descriptions' images and installed pack artwork.

use std::fmt;
use std::net::{IpAddr, SocketAddr};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use axlauncher_network_spi::FetchError;
use reqwest::{
    Client,
    dns::{Addrs, Name, Resolve, Resolving},
};
use url::Url;

use crate::{DnsResolution, DohConfig, dns::DohResolver, redirect_policy, transfer};
use transfer::TransferError;

const MAX_IMAGE_BYTES: usize = 8 * 1024 * 1024;
// Applies to establishing a connection. The desktop gateway sets the full request deadline.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
// Reuse a few connections to each CDN without retaining the full request concurrency when idle.
const MAX_IDLE_CONNECTIONS_PER_HOST: usize = 4;
static CLIENT: OnceLock<Result<Client, ProjectImageError>> = OnceLock::new();
static PACK_DOH: OnceLock<Result<Client, ProjectImageError>> = OnceLock::new();
static PACK_SYSTEM: OnceLock<Result<Client, ProjectImageError>> = OnceLock::new();

pub enum ImageKind {
    Description,
    Pack(DnsResolution),
}

/// A failure while retrieving an image for a project description.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProjectImageError {
    InvalidUrl,
    Redirect(String),
    Timeout(String),
    TooLarge,
    TemporaryTransport(String),
    TemporaryHttp {
        status: u16,
        retry_after: Option<Duration>,
    },
    HttpRejected(u16),
    Internal(String),
}

impl ProjectImageError {
    /// Transient failures permit retry after this delay. Permanent failures yield `None`.
    pub fn retry_delay(&self) -> Option<Duration> {
        match self {
            Self::Timeout(_) | Self::TemporaryTransport(_) => Some(Duration::ZERO),
            Self::TemporaryHttp { retry_after, .. } => Some(retry_after.unwrap_or_default()),
            _ => None,
        }
    }
}

impl fmt::Display for ProjectImageError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidUrl => formatter.write_str("Invalid project image URL"),
            Self::Redirect(detail) => write!(formatter, "Project image redirect failed: {detail}"),
            Self::Timeout(detail) => write!(formatter, "Project image timed out: {detail}"),
            Self::TooLarge => formatter.write_str("Project image exceeds the response size limit"),
            Self::TemporaryTransport(detail) => {
                write!(formatter, "Temporary transport error: {detail}")
            }
            Self::TemporaryHttp {
                status,
                retry_after: Some(delay),
            } => {
                write!(formatter, "Temporary HTTP {status} (retry after {delay:?})")
            }
            Self::TemporaryHttp {
                status,
                retry_after: None,
            } => {
                write!(formatter, "Temporary HTTP {status}")
            }
            Self::HttpRejected(status) => write!(formatter, "HTTP {status}"),
            Self::Internal(detail) => write!(formatter, "Internal image request error: {detail}"),
        }
    }
}

impl std::error::Error for ProjectImageError {}

impl From<TransferError> for ProjectImageError {
    fn from(error: TransferError) -> Self {
        match error {
            TransferError::Redirect(detail) => Self::Redirect(detail),
            TransferError::Fetch(FetchError::Transport {
                kind: axlauncher_network_spi::TransportFailure::Timeout(_),
                detail,
            }) => Self::Timeout(detail),
            TransferError::Fetch(
                FetchError::Retryable(detail) | FetchError::Transport { detail, .. },
            ) => Self::TemporaryTransport(detail),
            TransferError::Fetch(FetchError::HttpRetryable {
                status,
                retry_after,
            }) => Self::TemporaryHttp {
                status,
                retry_after,
            },
            TransferError::Fetch(FetchError::Rejected { status, .. }) => Self::HttpRejected(status),
            TransferError::Fetch(FetchError::Fatal(detail)) => Self::Internal(detail),
        }
    }
}

fn allows_image(url: &Url) -> bool {
    matches!(url.scheme(), "http" | "https")
        && url.username().is_empty()
        && url.password().is_none()
}

fn allows_pack_image(url: &Url) -> bool {
    allows_image(url)
        && url.scheme() == "https"
        && url.port().is_none()
        && matches!(
            url.host_str(),
            Some(
                "cdn.modrinth.com"
                    | "media.forgecdn.net"
                    | "mediafilez.forgecdn.net"
                    | "edge.forgecdn.net"
            )
        )
}

struct PackResolver(DohResolver);

impl Resolve for PackResolver {
    fn resolve(&self, name: Name) -> Resolving {
        // Filter before any connection, including when DoH falls back to system DNS.
        let lookup = self.0.resolve(name);
        Box::pin(async move { Ok(pack_addresses(lookup.await?)?) })
    }
}

fn pack_addresses(addresses: impl Iterator<Item = SocketAddr>) -> std::io::Result<Addrs> {
    let addresses: Vec<_> = addresses.filter(|addr| public_address(addr.ip())).collect();
    if addresses.is_empty() {
        return Err(std::io::ErrorKind::PermissionDenied.into());
    }
    Ok(Box::new(addresses.into_iter()))
}

fn public_address(ip: IpAddr) -> bool {
    match ip.to_canonical() {
        IpAddr::V4(v4) => {
            !v4.is_private()
                && !v4.is_loopback()
                && !v4.is_link_local()
                && !v4.is_documentation()
                && !matches!(
                    v4.octets(),
                    [0 | 224..=255, ..]
                        | [100, 64..=127, ..]
                        | [192, 0, 0, _]
                        | [192, 88, 99, _]
                        | [198, 18 | 19, ..]
                )
        }
        // Only global unicast, excluding protocol assignments, documentation and 6to4.
        IpAddr::V6(v6) => {
            matches!(v6.segments(), [0x2000..=0x3fff, ..])
                && !matches!(
                    v6.segments(),
                    [0x2001, 0..=0x1ff | 0xdb8, ..] | [0x2002 | 0x3fff, ..]
                )
        }
    }
}

impl ImageKind {
    /// Apply the same destination policy initially and at every redirect.
    pub async fn download(self, url: &str) -> Result<Vec<u8>, ProjectImageError> {
        let (cache, allow): (_, fn(&Url) -> bool) = match self {
            Self::Description => (&CLIENT, allows_image),
            Self::Pack(DnsResolution::Doh) => (&PACK_DOH, allows_pack_image),
            Self::Pack(DnsResolution::System) => (&PACK_SYSTEM, allows_pack_image),
        };
        if !Url::parse(url).is_ok_and(|url| allow(&url)) {
            return Err(ProjectImageError::InvalidUrl);
        }
        let client = cache
            .get_or_init(|| image_client(self, allow))
            .as_ref()
            .map_err(Clone::clone)?;
        download(client, url).await
    }
}

async fn download(client: &Client, url: &str) -> Result<Vec<u8>, ProjectImageError> {
    let response = transfer::open(client, url, None, None, None).await?;
    if response
        .length
        .is_some_and(|size| size > MAX_IMAGE_BYTES as u64)
    {
        return Err(ProjectImageError::TooLarge);
    }

    let mut body = response.body;
    let mut bytes = Vec::new();
    while let Some(chunk) = body.read().await? {
        if chunk.len() > MAX_IMAGE_BYTES - bytes.len() {
            return Err(ProjectImageError::TooLarge);
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}

fn image_client(kind: ImageKind, allow: fn(&Url) -> bool) -> Result<Client, ProjectImageError> {
    let builder = match kind {
        ImageKind::Description => Client::builder(),
        // A proxy could resolve the hostname again after filtering the actual connection targets.
        ImageKind::Pack(dns) => {
            let resolver = DohResolver::new(DohConfig::for_resolution(dns))
                .map_err(|error| ProjectImageError::Internal(error.to_string()))?;
            Client::builder()
                .no_proxy()
                .dns_resolver(Arc::new(PackResolver(resolver)))
        }
    };
    builder
        .user_agent(concat!("Axolotl-2.0/", env!("CARGO_PKG_VERSION")))
        .redirect(redirect_policy(Some(allow)))
        .connect_timeout(CONNECT_TIMEOUT)
        .pool_max_idle_per_host(MAX_IDLE_CONNECTIONS_PER_HOST)
        .build()
        .map_err(|error| ProjectImageError::Internal(error.without_url().to_string()))
}

#[cfg(test)]
#[path = "../../../../tests/backend/owners/network/src/project_images.rs"]
mod tests;
