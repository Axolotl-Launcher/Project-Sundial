// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_network_spi::{DownloadCandidate, FetchKind, Gate, Role, ServiceHost, Tier};
use std::num::NonZeroUsize;
use tokio::sync::Semaphore;
use url::Url;

/// Scheme prefix for mirror download URLs.
const MIRROR_SCHEME: &str = "https://";

const BMCLAPI_CONNECTIONS: usize = 16;
const MCIM_CONNECTIONS: usize = 4;
const ALIYUN_CONNECTIONS: usize = 16;

static BMCLAPI_BUFFERED: Semaphore = Semaphore::const_new(BMCLAPI_CONNECTIONS);
static MCIM_BUFFERED: Semaphore = Semaphore::const_new(MCIM_CONNECTIONS);
static ALIYUN_BUFFERED: Semaphore = Semaphore::const_new(ALIYUN_CONNECTIONS);

/// The user's order for public sources.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum MirrorPreference {
    #[default]
    Auto,
    OfficialOnly,
    MirrorPreferred,
}

/// Endpoints supplied by the application for the supported public mirrors.
#[derive(Debug, Default, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct MirrorHosts {
    pub bmclapi: Option<ServiceHost>,
    pub mcim: Option<ServiceHost>,
    pub aliyun: Option<ServiceHost>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mirror {
    Bmclapi,
    Mcim,
    Aliyun,
}

impl Mirror {
    fn host(self, hosts: &MirrorHosts) -> Option<&str> {
        match self {
            Self::Bmclapi => &hosts.bmclapi,
            Self::Mcim => &hosts.mcim,
            Self::Aliyun => &hosts.aliyun,
        }
        .as_ref()
        .map(AsRef::as_ref)
    }

    fn for_host(host: &str, hosts: &MirrorHosts) -> Option<Self> {
        [Self::Bmclapi, Self::Mcim, Self::Aliyun]
            .into_iter()
            .find(|mirror| mirror.host(hosts) == Some(host))
    }
}

/// Source preferences and configured endpoints for downloads.
#[derive(Debug, Default, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct MirrorSettings {
    pub metadata: MirrorPreference,
    pub files: MirrorPreference,
    pub maven_central: MirrorPreference,
    #[serde(default)]
    pub content_files: MirrorPreference,
    pub hosts: MirrorHosts,
}

#[derive(Debug, Default)]
pub(super) struct Mirrors {
    settings: MirrorSettings,
    ranking: crate::ranking::Ranking,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Alternate {
    pub(super) url: String,
    pub(super) preferred: bool,
}
pub(super) fn download_host(
    mirrors: Option<&Mirrors>,
    host: &str,
) -> axlauncher_network_spi::DownloadHost {
    use axlauncher_network_spi::{DownloadHost, HostKind};
    let mirror = mirrors.and_then(|m| m.mirror_for_host(host));
    let (kind, cap) = match mirror {
        Some(Mirror::Mcim) => (HostKind::Mcim, MCIM_CONNECTIONS),
        Some(Mirror::Bmclapi) => (HostKind::Other, BMCLAPI_CONNECTIONS),
        Some(Mirror::Aliyun) => (HostKind::Other, ALIYUN_CONNECTIONS),
        None => match host {
            "resources.download.minecraft.net" => (HostKind::Mojang, 256),
            "libraries.minecraft.net"
            | "launchermeta.mojang.com"
            | "piston-meta.mojang.com"
            | "piston-data.mojang.com"
            | "launcher.mojang.com" => (HostKind::Mojang, 64),
            host if content_host(host) => (HostKind::ContentCdn, 256),
            _ => (HostKind::Other, 16),
        },
    };
    DownloadHost {
        kind,
        limit: NonZeroUsize::new(cap).unwrap(),
    }
}

pub(super) fn content_host(host: &str) -> bool {
    matches!(
        host,
        "cdn.modrinth.com" | "edge.forgecdn.net" | "media.forgecdn.net" | "mediafilez.forgecdn.net"
    )
}

impl Mirrors {
    pub(super) fn new(settings: MirrorSettings) -> Self {
        Self {
            settings,
            ranking: crate::ranking::Ranking::default(),
        }
    }

    pub(super) fn alternate(&self, original: &str, kind: FetchKind) -> Option<Alternate> {
        let original = Url::parse(original).ok()?;
        let upstream = original.host_str()?;
        let (mirror, path) = mirror_path(&original, upstream)?;
        let host = mirror.host(&self.settings.hosts)?;
        let preference = match (mirror, kind) {
            (Mirror::Mcim, FetchKind::File) if self.content(original.as_str()) => {
                self.settings.content_files
            }
            (Mirror::Mcim, _) => return None,
            (Mirror::Aliyun, _) => self.settings.maven_central,
            (_, FetchKind::Metadata | FetchKind::UnverifiedMetadata) => self.settings.metadata,
            (_, FetchKind::File | FetchKind::UnverifiedFile) => self.settings.files,
        };
        if preference == MirrorPreference::OfficialOnly
            || (preference == MirrorPreference::Auto
                && matches!(
                    kind,
                    FetchKind::UnverifiedMetadata | FetchKind::UnverifiedFile
                ))
        {
            return None;
        }
        let preferred = preference == MirrorPreference::MirrorPreferred;
        let mut url = Url::parse(&format!("{MIRROR_SCHEME}{host}{path}")).ok()?;
        url.set_query(original.query());
        Some(Alternate {
            url: url.into(),
            preferred,
        })
    }

    fn mirror_for_host(&self, host: &str) -> Option<Mirror> {
        Mirror::for_host(host, &self.settings.hosts)
    }

    pub(super) fn is_mirror_host(&self, host: &str) -> bool {
        self.mirror_for_host(host).is_some()
    }
    pub(super) fn is_mirror(&self, url: &str) -> bool {
        Url::parse(url).is_ok_and(|url| url.host_str().is_some_and(|h| self.is_mirror_host(h)))
    }
    pub(super) fn permits_content(&self, url: &Url, allow: fn(&Url) -> bool) -> bool {
        if url.scheme() != "https"
            || url.port().is_some()
            || !url.username().is_empty()
            || url.password().is_some()
            || url.query().is_some()
            || url.fragment().is_some()
            || self.settings.content_files == MirrorPreference::OfficialOnly
        {
            return false;
        }
        let Some(host) = Mirror::Mcim.host(&self.settings.hosts) else {
            return false;
        };
        if url.host_str() != Some(host) {
            return false;
        }
        let mut upstream = url.clone();
        let official = if url.path().starts_with("/data/") {
            "cdn.modrinth.com"
        } else if url.path().starts_with("/files/") {
            "edge.forgecdn.net"
        } else {
            return false;
        };
        upstream.set_host(Some(official)).is_ok() && allow(&upstream)
    }
    pub(super) fn content(&self, url: &str) -> bool {
        Url::parse(url).is_ok_and(|url| url.host_str().is_some_and(content_host))
    }
    pub(super) fn empirical(&self, url: &str) -> bool {
        if self.content(url)
            || self
                .settings
                .hosts
                .mcim
                .as_ref()
                .is_some_and(|h| Url::parse(url).is_ok_and(|u| u.host_str() == Some(h.as_ref())))
        {
            return self.settings.content_files == MirrorPreference::MirrorPreferred;
        }
        self.alternate(url, FetchKind::File).is_some() || self.is_mirror(url)
    }
    pub(super) fn candidates(
        &self,
        book: &crate::health::Book,
        originals: &[&str],
        kind: FetchKind,
        size: Option<u64>,
    ) -> Vec<DownloadCandidate> {
        let (items, prefer, content) = collect(self, originals, kind);
        self.ranking.order(book, items, size, prefer, !content)
    }
    pub(super) fn buffered_quota(&self, host: &str) -> Option<&'static Semaphore> {
        match self.mirror_for_host(host) {
            Some(Mirror::Bmclapi) => Some(&BMCLAPI_BUFFERED),
            Some(Mirror::Mcim) => Some(&MCIM_BUFFERED),
            Some(Mirror::Aliyun) => Some(&ALIYUN_BUFFERED),
            None => None,
        }
    }
}

pub(super) async fn fetch_alternate<T, E>(
    original: &str,
    mirror: Option<Alternate>,
    fetch: impl AsyncFn(&str) -> Result<T, E>,
) -> Result<T, E> {
    let Some(mirror) = mirror else {
        return fetch(original).await;
    };
    if mirror.preferred {
        return match fetch(&mirror.url).await {
            Ok(value) => Ok(value),
            Err(_) => fetch(original).await,
        };
    }
    let original = fetch(original).await;
    match original {
        Ok(_) => original,
        Err(_) => fetch(&mirror.url).await.or(original),
    }
}

fn collect(
    mirrors: &Mirrors,
    originals: &[&str],
    kind: FetchKind,
) -> (Vec<DownloadCandidate>, bool, bool) {
    let mut items = Vec::new();
    let mut prefer = false;
    let mut content = false;
    for &url in originals {
        if mirrors.is_mirror(url) || items.iter().any(|c: &DownloadCandidate| c.url == url) {
            continue;
        }
        let is_content = mirrors.content(url);
        content |= is_content;
        items.push(DownloadCandidate::from(url));
        let Some(mirror) = mirrors.alternate(url, kind) else {
            continue;
        };
        if items.iter().any(|c| c.url == mirror.url) {
            continue;
        }
        prefer |= mirror.preferred;
        let community = Url::parse(&mirror.url).is_ok_and(|u| {
            matches!(
                u.host_str().and_then(|h| mirrors.mirror_for_host(h)),
                Some(Mirror::Mcim | Mirror::Bmclapi)
            )
        });
        let tier = if is_content && !mirror.preferred {
            Tier::Fallback
        } else {
            Tier::Primary
        };
        items.push(DownloadCandidate {
            url: mirror.url,
            role: Role::Mirror,
            tier,
            community,
            gate: Gate::Ready,
        });
    }
    (items, prefer, content)
}
fn mirror_path(url: &Url, host: &str) -> Option<(Mirror, String)> {
    if !(url.scheme() == "https" || allows_legacy_http_scheme(url.scheme()))
        || url.port().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return None;
    }
    let path = url.path();
    if url.query().is_none()
        && let Some(path) = bmclapi_path(host, path)
    {
        return Some((Mirror::Bmclapi, path));
    }
    if url.scheme() != "https" {
        return None;
    }
    if matches!(host, "repo.maven.apache.org" | "repo1.maven.org") && url.query().is_none() {
        let artifact = path
            .strip_prefix("/maven2/")
            .filter(|path| !path.is_empty())?;
        return Some((Mirror::Aliyun, format!("/repository/public/{artifact}")));
    }
    let path = match host {
        "cdn.modrinth.com" if path.starts_with("/data/") && url.query().is_none() => path.into(),
        "edge.forgecdn.net" | "media.forgecdn.net" | "mediafilez.forgecdn.net"
            if path.starts_with("/files/") && url.query().is_none() =>
        {
            path.into()
        }
        _ => return None,
    };
    Some((Mirror::Mcim, path))
}

#[axlauncher_attributes::compat_scope]
fn bmclapi_path(host: &str, path: &str) -> Option<String> {
    let path = match host {
        "launchermeta.mojang.com" | "piston-meta.mojang.com" | "piston-data.mojang.com"
            if mojang_path(path) =>
        {
            path.into()
        }
        #[compat(
            reason = "Rewrite legacy launcher.mojang.com manifest URLs to BMCLAPI",
            remove_when = "Legacy Mojang manifests referencing launcher.mojang.com are no longer mirrored"
        )]
        "launcher.mojang.com" if mojang_path(path) => path.into(),
        "resources.download.minecraft.net" => format!("/assets{path}"),
        "libraries.minecraft.net" | "maven.minecraftforge.net" | "maven.fabricmc.net" => {
            format!("/maven{path}")
        }
        "files.minecraftforge.net" if path.starts_with("/maven/") => path.into(),
        "files.minecraftforge.net" if path == "/net/minecraftforge/forge/promotions_slim.json" => {
            format!("/maven{path}")
        }
        "maven.neoforged.net" => {
            let releases = path.strip_prefix("/releases/net/neoforged/")?;
            format!("/maven/net/neoforged/{releases}")
        }
        "meta.fabricmc.net" if path.starts_with("/v2/versions/") => format!("/fabric-meta{path}"),
        "authlib-injector.yushi.moe" if path.starts_with("/artifact/") => {
            format!("/mirrors/authlib-injector{path}")
        }
        _ => return None,
    };
    Some(path)
}

fn mojang_path(path: &str) -> bool {
    path == "/mc/game/version_manifest_v2.json"
        || is_legacy_v1_manifest(path)
        || [
            "/v1/packages/",
            "/v1/objects/",
            "/v1/products/java-runtime/",
        ]
        .iter()
        .any(|prefix| path.starts_with(prefix))
}

#[axlauncher_attributes::compat(
    reason = "Allow plain-HTTP legacy Mojang and Forge URLs to be upgraded onto HTTPS BMCLAPI",
    remove_when = "Historical manifests containing plain-HTTP URLs are no longer mirrored"
)]
fn allows_legacy_http_scheme(scheme: &str) -> bool {
    scheme == "http"
}

#[axlauncher_attributes::compat(
    reason = "Rewrite legacy Mojang v1 version_manifest.json requests to BMCLAPI",
    remove_when = "Mojang v1 version_manifest.json mirroring is dropped"
)]
fn is_legacy_v1_manifest(path: &str) -> bool {
    path == "/mc/game/version_manifest.json"
}

#[cfg(test)]
#[path = "../../../../tests/backend/owners/network/src/mirrors.rs"]
mod tests;
