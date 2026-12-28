// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::diagnostics::{self, RunReport};
use crate::desktop::DesktopRuntime;
use axlauncher_crash_analysis::{Candidate, Limits, RedactionCounts, select};
pub use axlauncher_log_share::{Insights, LogId, UploadedFile};
use axlauncher_log_share::{LogShare, LogShareError, MetadataEntry, Upload, UploadFile, Uploaded};
use axlauncher_network::{DnsResolution, auth::AuthHttp};
use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
};

type ClientCache = Mutex<Option<Arc<LogShare<AuthHttp>>>>;
type Redactions = BTreeMap<String, RedactionCounts>;
static DOH: ClientCache = Mutex::new(None);
static SYSTEM: ClientCache = Mutex::new(None);
static HISTORY: Mutex<Vec<UploadRecord>> = Mutex::new(Vec::new());

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Provider {
    LogShare,
    McLogs,
}

#[derive(Clone)]
pub struct UploadRecord {
    provider: Provider,
    uploaded: Uploaded,
}
impl UploadRecord {
    pub fn provider(&self) -> Provider {
        self.provider
    }
    fn same_log(&self, other: &Self) -> bool {
        self.provider == other.provider && self.id() == other.id()
    }
    pub fn id(&self) -> &LogId {
        &self.uploaded.id
    }
    pub fn url(&self) -> &str {
        self.uploaded.url.as_str()
    }
    pub fn is_deletable(&self) -> bool {
        self.uploaded.token.is_some() && !self.uploaded.deduplicated
    }
    pub fn requires_file_selection(&self) -> bool {
        self.uploaded.requires_file_selection
    }
    pub fn files(&self) -> &[UploadedFile] {
        &self.uploaded.files
    }
}

/// Only a freshly prepared preview can be consumed by an upload request.
pub struct UploadPreview {
    provider: Provider,
    upload: Upload,
    counts: RedactionCounts,
}
impl UploadPreview {
    pub fn provider(&self) -> Provider {
        self.provider
    }
    pub fn files(&self) -> impl Iterator<Item = (&str, usize)> {
        self.upload
            .files
            .iter()
            .map(|file| (file.name.as_str(), file.content.len()))
    }
    pub fn counts(&self) -> RedactionCounts {
        self.counts
    }
    pub fn metadata(&self) -> impl Iterator<Item = (&str, &str)> {
        self.upload.metadata.iter().filter_map(|entry| {
            entry
                .visible
                .then_some((entry.key.as_str(), entry.value.as_str()?))
        })
    }
    pub fn source(&self) -> &str {
        &self.upload.source
    }
    pub fn content(&self, name: &str) -> Option<&str> {
        self.upload
            .files
            .iter()
            .find(|file| file.name == name)
            .map(|file| file.content.as_str())
    }
}

fn client() -> Result<Arc<LogShare<AuthHttp>>, LogShareError> {
    let dns = axlauncher_worker::dns_resolution();
    let cache = match dns {
        DnsResolution::Doh => &DOH,
        DnsResolution::System => &SYSTEM,
    };
    let mut cache = cache
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(client) = &*cache {
        return Ok(Arc::clone(client));
    }
    let transport = AuthHttp::desktop(dns).map_err(|_| LogShareError::Transport)?;
    let client = Arc::new(LogShare::new(transport));
    *cache = Some(Arc::clone(&client));
    Ok(client)
}

async fn prepare_request(report: &RunReport) -> Result<UploadPreview, String> {
    let limits = client()
        .map_err(|error| error.to_string())?
        .limits()
        .await
        .map_err(|error| error.to_string())?;
    let (files, redactions) = candidates(report)?;
    let mut upload = Upload {
        files: Vec::new(),
        metadata: metadata(report),
        source: concat!("axolotl/", env!("CARGO_PKG_VERSION")).to_owned(),
    };
    fit_upload(&mut upload, &files, &limits).map_err(|error| error.to_string())?;
    let mut counts = RedactionCounts::default();
    for file in &upload.files {
        if let Some(redacted) = redactions.get(&file.name) {
            counts.tokens += redacted.tokens;
            counts.user_paths += redacted.user_paths;
            counts.ips += redacted.ips;
            counts.player += redacted.player;
        }
    }
    Ok(UploadPreview {
        provider: Provider::LogShare,
        upload,
        counts,
    })
}

pub fn prepare_mclogs(report: &RunReport, selected: &str) -> Result<UploadPreview, String> {
    let mut entries = diagnostics::export::redacted_files(report, |name| {
        name.strip_prefix("logs/") == Some(selected)
    })?;
    let (entry, counts) = entries.pop().ok_or("The selected log is unavailable.")?;
    axlauncher_log_share::validate_mclogs(&entry.content).map_err(|e| e.to_string())?;
    let upload = Upload {
        files: vec![UploadFile {
            name: entry.name,
            content: entry.content,
        }],
        metadata: Vec::new(),
        source: String::new(),
    };
    Ok(UploadPreview {
        provider: Provider::McLogs,
        upload,
        counts,
    })
}

fn candidates(report: &RunReport) -> Result<(Vec<Candidate>, Redactions), String> {
    let entries = diagnostics::export::redacted_files(report, |name| {
        name.starts_with("logs/") || name == "analysis.json"
    })?;
    let mut redactions = BTreeMap::new();
    let files = entries
        .into_iter()
        .map(|(entry, counts)| {
            let priority = match entry.name.as_str() {
                "logs/crash-report.txt" => 0,
                "logs/console.log" => 1,
                "logs/hs-err.log" => 2,
                "logs/latest.log" => 3,
                _ => 4,
            };
            redactions.insert(entry.name.clone(), counts);
            Candidate {
                name: entry.name,
                content: entry.content,
                priority,
            }
        })
        .collect::<Vec<_>>();
    Ok((files, redactions))
}

fn fit_upload(
    upload: &mut Upload,
    candidates: &[Candidate],
    limits: &axlauncher_log_share::Limits,
) -> Result<(), LogShareError> {
    let files = limits.max_files.min(200);
    let mut bytes = limits
        .max_total_bytes
        .min(20 * 1024 * 1024)
        .min(limits.max_request_body_bytes);
    loop {
        upload.files = select(candidates, Limits { files, bytes })
            .into_iter()
            .filter(|file| {
                file.name != "analysis.json"
                    || serde_json::from_str::<serde_json::Value>(&file.content).is_ok()
            })
            .map(|file| UploadFile {
                name: file.name,
                content: file.content,
            })
            .collect();
        match axlauncher_log_share::validate_body_size(upload, limits.max_request_body_bytes) {
            Err(LogShareError::TooLarge) if !upload.files.is_empty() && bytes > 1 => bytes /= 2,
            result => return result,
        }
    }
}

fn metadata(report: &RunReport) -> Vec<MetadataEntry> {
    let finding_ids = report
        .analysis()
        .primary
        .iter()
        .chain(&report.analysis().secondary)
        .map(|finding| finding.id)
        .collect::<Vec<_>>();
    [
        ("launcher", env!("CARGO_PKG_VERSION").to_owned()),
        ("minecraft", report.share_version()),
        ("os", std::env::consts::OS.to_owned()),
        ("findings", <[_]>::join(&finding_ids, ",")),
    ]
    .into_iter()
    .map(|(key, value)| MetadataEntry {
        key: key.to_owned(),
        label: key.to_owned(),
        value: serde_json::Value::String(value),
        visible: true,
    })
    .collect()
}

async fn upload_request(preview: UploadPreview) -> Result<UploadRecord, String> {
    let client = client().map_err(|error| error.to_string())?;
    let uploaded = match preview.provider {
        Provider::LogShare => client.upload(&preview.upload).await,
        Provider::McLogs => {
            let [file] = preview.upload.files.as_slice() else {
                return Err(LogShareError::InvalidRequest.to_string());
            };
            client.upload_mclogs(&file.content).await
        }
    }
    .map_err(|error| error.to_string())?;
    let record = UploadRecord {
        provider: preview.provider,
        uploaded,
    };
    let mut history = HISTORY
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    remember_upload(&mut history, &record);
    Ok(record)
}

fn remember_upload(history: &mut Vec<UploadRecord>, record: &UploadRecord) {
    if record.is_deletable() || !history.iter().any(|previous| previous.same_log(record)) {
        history.retain(|previous| !previous.same_log(record));
        history.push(record.clone());
    }
}

pub fn history() -> Vec<UploadRecord> {
    HISTORY
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone()
}

pub fn record(original: &UploadRecord) -> Option<UploadRecord> {
    HISTORY
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .iter()
        .find(|record| record.same_log(original))
        .cloned()
}

async fn delete_request(original: &UploadRecord) -> Result<(), String> {
    let record = record(original).ok_or("Upload record is no longer available.")?;
    let token = record
        .uploaded
        .token
        .as_ref()
        .ok_or("A deduplicated upload cannot be deleted from this session.")?;
    let client = client().map_err(|error| error.to_string())?;
    match record.provider {
        Provider::McLogs => client
            .delete_mclogs(token, record.id())
            .await
            .map_err(|e| e.to_string())?,
        Provider::LogShare => {
            let result = client
                .delete(token, std::slice::from_ref(record.id()))
                .await
                .map_err(|e| e.to_string())?;
            if !result.deleted.contains(record.id()) {
                return Err(result
                    .failed
                    .first()
                    .map(|failure| failure.message.clone())
                    .unwrap_or_else(|| "LogShare did not confirm deletion.".to_owned()));
            }
        }
    }
    HISTORY
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .retain(|previous| !previous.same_log(&record));
    Ok(())
}

async fn insights_request(record: &UploadRecord, file: &str) -> Result<Insights, String> {
    if record.provider != Provider::LogShare {
        return Err(LogShareError::InvalidRequest.to_string());
    }
    if record.requires_file_selection()
        && !record
            .files()
            .iter()
            .any(|candidate| candidate.name == file)
    {
        return Err("Select a file from this upload.".to_owned());
    }
    client()
        .map_err(|error| error.to_string())?
        .insights(record.id(), file)
        .await
        .map_err(|error| error.to_string())
}

pub fn prepare(runtime: &DesktopRuntime, report: &RunReport) -> Result<UploadPreview, String> {
    runtime.drive_owner_work(prepare_request(report))
}
pub fn upload(runtime: &DesktopRuntime, preview: UploadPreview) -> Result<UploadRecord, String> {
    runtime.drive_owner_work(upload_request(preview))
}
pub fn delete(runtime: &DesktopRuntime, record: &UploadRecord) -> Result<(), String> {
    runtime.drive_owner_work(delete_request(record))
}
pub fn insights(
    runtime: &DesktopRuntime,
    record: &UploadRecord,
    file: &str,
) -> Result<Insights, String> {
    runtime
        .wait_local_background(insights_request(record, file))
        .map_err(|error| error.to_string())?
}

#[cfg(test)]
#[path = "../../../../../tests/backend/core/src/desktop/launching/log_share.rs"]
mod tests;
