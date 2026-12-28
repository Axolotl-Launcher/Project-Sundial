// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

pub use axlauncher_crash_analysis::Finding;
use axlauncher_crash_analysis::{Analysis, Redactor};
use axlauncher_event::EventScope;
use axlauncher_launch::plan::Session;
use axlauncher_spi::game::LaunchCommand;
use axlauncher_spi::game::{GameRun, GameTermination};
use std::{
    collections::VecDeque,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, OnceLock},
};

mod build;
pub(super) mod export;
pub use export::export;

pub const EXPORT_FILENAME: &str = "axolotl-diagnostics.zip";

pub struct RunReport {
    analysis: Analysis,
    termination: GameTermination,
    console_log: PathBuf,
    version: String,
    entries: Vec<axlauncher_launch::artifacts::BundleEntry>,
    redactor: Redactor,
    notices: Vec<String>,
}

/// A local, redacted log snapshot. Line numbers are one-based.
pub struct LogPreview {
    pub name: String,
    pub text: String,
    pub evidence_line: Option<usize>,
}

impl RunReport {
    /// Only use the files captured for this attempt, never a newer log on disk.
    pub fn log_previews(&self) -> Vec<LogPreview> {
        let primary = self.analysis.primary.as_ref();
        self.entries
            .iter()
            .filter_map(|entry| {
                let name = entry.name.strip_prefix("logs/")?;
                if entry.content.trim().is_empty() {
                    return None;
                }
                // A terminal exception can originate in several files. A line number
                // alone is not sufficient to identify its source.
                let evidence_line = primary.and_then(|finding| {
                    let evidence = finding.evidence.first()?;
                    let index = evidence.line.checked_sub(1)?;
                    let line = entry.content.lines().nth(index)?;
                    let needle = evidence.text.trim().trim_end_matches(':');
                    (!needle.is_empty() && line.contains(needle)).then_some(evidence.line)
                });
                Some(LogPreview {
                    name: name.to_owned(),
                    text: self.redact_text(&entry.content),
                    evidence_line,
                })
            })
            .collect()
    }

    /// Use the same session-specific masking for diagnostic excerpts and logs.
    pub fn redact_text(&self, text: &str) -> String {
        self.redactor.redact(text).0
    }

    pub fn analysis(&self) -> &Analysis {
        &self.analysis
    }
    pub(super) fn share_version(&self) -> String {
        self.redactor.redact(&self.version).0
    }
    pub fn notices(&self) -> &[String] {
        &self.notices
    }
    pub fn is_startup_failure(&self) -> bool {
        matches!(
            self.termination,
            axlauncher_spi::game::GameTermination::StartupFailed(_)
        )
    }
    pub fn termination(&self) -> axlauncher_spi::game::GameTermination {
        self.termination
    }
    pub fn console_log(&self) -> &Path {
        &self.console_log
    }
}

type Reports = VecDeque<(EventScope, Arc<RunReport>)>;
fn reports() -> &'static Mutex<Reports> {
    static REPORTS: OnceLock<Mutex<Reports>> = OnceLock::new();
    REPORTS.get_or_init(Mutex::default)
}

pub fn report(scope: EventScope) -> Option<Arc<RunReport>> {
    reports()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .iter()
        .find(|(key, _)| *key == scope)
        .map(|(_, report)| Arc::clone(report))
}

pub(super) fn record(
    scope: EventScope,
    job: &super::LaunchJob,
    command: &LaunchCommand,
    run: &GameRun,
    session: &Session,
) -> Result<bool, String> {
    if run.artifacts.is_none() {
        return Ok(false);
    }
    let report = Arc::new(build::build(job, command, run, session)?);
    let mut reports = reports()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    reports.retain(|(previous, _)| *previous != scope);
    reports.push_back((scope, report));
    while reports.len() > 8 {
        reports.pop_front();
    }
    Ok(true)
}

impl super::LaunchJob {
    fn diagnostic_cache(&self) -> std::io::Result<Option<axlauncher_content_index::Cache>> {
        self.instance
            .content_instance()
            .map(|instance| instance.read_cache())
            .transpose()
    }
}
