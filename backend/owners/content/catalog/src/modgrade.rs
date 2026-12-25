// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Project-level Modgrade results. Never infer the safety of a particular download.

use std::collections::{BTreeMap, VecDeque};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

use axlauncher_network::metadata::{MetadataError, MetadataHttp, MetadataMethod, MetadataResponse};
use serde::Deserialize;
use url::Url;

const LOOKUP: &str = "https://modgrade.com/api/v1/projects";
const TTL: Duration = Duration::from_secs(300);
const MINUTE: Duration = Duration::from_secs(60);
static CACHE: LazyLock<Mutex<Cache>> = LazyLock::new(Mutex::default);

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Project {
    platform: &'static str,
    id: String,
}

impl Project {
    pub fn modrinth(id: &str) -> Option<Self> {
        (!id.is_empty() && id.len() <= 16 && id.bytes().all(|b| b.is_ascii_alphanumeric())).then(
            || Self {
                platform: "modrinth",
                id: id.into(),
            },
        )
    }

    pub fn curseforge(id: &str) -> Option<Self> {
        let id = id.parse::<std::num::NonZeroU32>().ok()?;
        Some(Self {
            platform: "curseforge",
            id: id.to_string(),
        })
    }

    fn url(&self) -> Result<Url, Error> {
        let mut url = Url::parse(LOOKUP).map_err(|_| Error::Invalid)?;
        url.query_pairs_mut().append_pair(self.platform, &self.id);
        Ok(url)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Passed,
    Warning,
    Malware,
    OtherPlatform,
    Unconfirmed,
    NotChecked,
}

#[derive(Clone, Debug)]
pub struct Report {
    pub status: Status,
    pub coverage: Option<(u32, u32)>,
    pub checked_at: Option<String>,
    page: Url,
}

impl Report {
    pub fn page(&self) -> &str {
        self.page.as_str()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Throttled,
    Unavailable,
    Invalid,
}

#[derive(Default)]
struct Cache {
    reports: BTreeMap<Project, (Instant, Option<Report>)>,
    requests: VecDeque<Instant>,
    cooldown: Option<(Instant, Duration)>,
}

impl Cache {
    fn reserve(&mut self, now: Instant) -> Result<(), Error> {
        self.requests
            .retain(|start| now.duration_since(*start) < MINUTE);
        if self.requests.len() >= 60
            || self
                .cooldown
                .is_some_and(|(t, d)| now.duration_since(t) < d)
        {
            return Err(Error::Throttled);
        }
        self.requests.push_back(now);
        Ok(())
    }

    fn pause(&mut self, now: Instant, seconds: u32) {
        let delay = Duration::from_secs(u64::from(seconds));
        let remaining = self
            .cooldown
            .map(|(t, d)| d.saturating_sub(now.duration_since(t)));
        self.cooldown = Some((now, delay.max(remaining.unwrap_or_default())));
    }

    fn store(&mut self, key: Project, report: Option<Report>, now: Instant) {
        self.reports.insert(key, (now, report));
    }

    fn cached(&mut self, key: &Project, now: Instant) -> Option<Option<Report>> {
        self.reports
            .retain(|_, (at, _)| now.duration_since(*at) < TTL);
        self.reports.get(key).map(|(_, report)| report.clone())
    }
}

fn cache() -> Result<std::sync::MutexGuard<'static, Cache>, Error> {
    CACHE.lock().map_err(|_| Error::Unavailable)
}

pub async fn lookup(key: Project) -> Result<Option<Report>, Error> {
    {
        let mut cache = cache()?;
        let now = Instant::now();
        if let Some(hit) = cache.cached(&key, now) {
            return Ok(hit);
        }
        cache.reserve(now)?;
    }
    let http = MetadataHttp::desktop(super::USER_AGENT).map_err(transport)?;
    let (cooldown, reply) = http
        .send(MetadataMethod::Get, key.url()?, "application/json")
        .await
        .map_err(transport)?;
    if let Some(seconds) = cooldown {
        cache()?.pause(Instant::now(), seconds);
    }
    let MetadataResponse::Body(body) = reply.map_err(transport)? else {
        return Err(Error::Invalid);
    };
    let report = parse(&key, &body)?;
    cache()?.store(key, report.clone(), Instant::now());
    Ok(report)
}

fn transport(error: MetadataError) -> Error {
    tracing::debug!(?error, "Modgrade lookup failed");
    match error {
        MetadataError::Http(429) => Error::Throttled,
        _ => Error::Unavailable,
    }
}

#[derive(Deserialize)]
struct Response {
    version: u32,
    results: Vec<Entry>,
}
#[derive(Deserialize)]
struct Entry {
    query: String,
    found: bool,
    malware_on_this_platform: Option<bool>,
    project: Option<Record>,
}
#[derive(Deserialize)]
struct Record {
    url: String,
    security: String,
    malware_confirmed: Option<bool>,
    checked_at: Option<String>,
    coverage: Option<Coverage>,
    modrinth_id: Option<String>,
    curseforge_id: Option<u32>,
}
#[derive(Deserialize)]
struct Coverage {
    checked: u32,
    latest_files: u32,
}

fn parse(key: &Project, bytes: &[u8]) -> Result<Option<Report>, Error> {
    let reply: Response = serde_json::from_slice(bytes).map_err(|_| Error::Invalid)?;
    let query = format!("{}:{}", key.platform, key.id);
    let row = reply
        .results
        .into_iter()
        .find(|e| e.query == query)
        .ok_or(Error::Invalid)?;
    if reply.version != 1 {
        return Err(Error::Invalid);
    }
    if !row.found && row.project.is_none() {
        return Ok(None);
    }
    let record = row.project.ok_or(Error::Invalid)?;
    let id = match key.platform {
        "modrinth" => record.modrinth_id,
        _ => record.curseforge_id.map(|id| id.to_string()),
    };
    let page = Url::parse(&record.url).map_err(|_| Error::Invalid)?;
    if !row.found || id.as_ref() != Some(&key.id) || !project_page(&page) {
        return Err(Error::Invalid);
    }
    if record
        .coverage
        .as_ref()
        .is_some_and(|c| c.checked > c.latest_files)
    {
        return Err(Error::Invalid);
    }
    let coverage = record.coverage.map(|c| (c.checked, c.latest_files));
    let status = match (record.security.as_str(), row.malware_on_this_platform) {
        ("malware", Some(false)) => Status::OtherPlatform,
        ("malware", Some(true)) if record.malware_confirmed == Some(true) => Status::Malware,
        ("malware", _) => Status::Unconfirmed,
        ("warning", _) => Status::Warning,
        ("passed", Some(false)) if coverage.is_none_or(|(n, total)| n == total && n > 0) => {
            Status::Passed
        }
        ("passed" | "not_checked", Some(false)) => Status::NotChecked,
        _ => return Err(Error::Invalid),
    };
    Ok(Some(Report {
        status,
        coverage,
        checked_at: record.checked_at,
        page,
    }))
}

fn project_page(url: &Url) -> bool {
    url.scheme() == "https"
        && url.host_str() == Some("modgrade.com")
        && url.port().is_none()
        && url.username().is_empty()
        && url.password().is_none()
        && url.path().starts_with("/minecraft/")
        && url.path().split('/').count() >= 4
}

#[cfg(test)]
#[path = "../../../../../tests/backend/owners/content/catalog/src/modgrade.rs"]
mod tests;
