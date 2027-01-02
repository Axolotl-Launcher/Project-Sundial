// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::{LaunchAttempt, LaunchFailure, LaunchOutcome};
pub use axlauncher_crash_analysis::Finding;
use axlauncher_crash_analysis::{Analysis, LogSource, RedactionCounts, Redactor};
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
#[cfg(feature = "dev-tools")]
mod sample;
#[cfg(feature = "dev-tools")]
pub use sample::CrashSample;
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

pub struct LogPreview {
    pub(super) name: String,
    text: String,
    pub(super) counts: RedactionCounts,
}

impl LogPreview {
    // no-trace: in-memory lookup in the captured launch report.
    pub fn text(&self) -> &str {
        &self.text
    }
}

fn log_name(source: LogSource) -> &'static str {
    match source {
        LogSource::Console => "console.log",
        LogSource::CrashReport => "crash-report.txt",
        LogSource::HsErr => "hs-err.log",
        LogSource::Latest => "latest.log",
        LogSource::Debug => "debug.log",
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LogLocation {
    pub name: &'static str,
    pub line: usize,
}

impl LogLocation {
    // no-trace: in-memory lookup in the captured launch report.
    pub fn for_finding(finding: &Finding) -> Option<Self> {
        let item = finding.evidence.first()?;
        Some(Self {
            name: log_name(item.log?),
            line: item.line,
        })
    }
}

impl RunReport {
    fn logs(&self) -> impl Iterator<Item = (&str, &str)> {
        self.entries.iter().filter_map(|entry| {
            let name = entry.name.strip_prefix("logs/")?;
            (!entry.content.trim_start().is_empty()).then_some((name, entry.content.as_str()))
        })
    }

    // no-trace: in-memory lookup in the captured launch report.
    pub fn log_names(&self) -> impl Iterator<Item = &str> {
        self.logs().map(|(name, _)| name)
    }

    // no-trace: local projection of sensitive log text without I/O.
    pub fn log_preview(&self, name: &str) -> Option<LogPreview> {
        let (_, content) = self.logs().find(|(log, _)| *log == name)?;
        let (text, counts) = self.redactor.redact(content);
        Some(LogPreview {
            name: name.to_owned(),
            text,
            counts,
        })
    }

    // no-trace: in-memory lookup in the captured launch report.
    pub fn primary_location(&self) -> Option<LogLocation> {
        if let Some(primary) = &self.analysis.primary {
            return LogLocation::for_finding(primary);
        }
        let (source, line) = self.analysis.unrecognized.as_ref()?.terminal_location?;
        Some(LogLocation {
            name: log_name(source),
            line,
        })
    }

    // no-trace: local projection of sensitive log text without I/O.
    pub fn evidence_excerpt(&self, finding: &Finding) -> Option<String> {
        let item = finding.evidence.first()?;
        self.redact_text(&item.text)
            .lines()
            .nth(item.line_in_event)
            .map(str::to_owned)
    }

    // no-trace: local projection of sensitive log text without I/O.
    pub fn primary_excerpt(&self) -> Option<String> {
        if let Some(primary) = &self.analysis.primary {
            return self.evidence_excerpt(primary);
        }
        let details = self.analysis.unrecognized.as_ref()?;
        if let Some(line) = &details.terminal_excerpt {
            return Some(self.redact_text(line));
        }
        self.redact_text(details.terminal_exception.as_deref()?)
            .lines()
            .next()
            .map(str::to_owned)
    }

    // no-trace: local projection of sensitive log text without I/O.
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
    // no-trace: in-memory lookup in the captured launch report.
    pub fn has_console_output(&self) -> bool {
        self.log_names()
            .any(|name| name == log_name(LogSource::Console))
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
) -> Result<bool, &'static str> {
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

impl LaunchAttempt {
    pub(super) async fn complete_run(
        mut self,
        outcome: axlauncher_launch::LaunchOutcome,
        session: &Session,
    ) -> Result<(), LaunchFailure> {
        let axlauncher_launch::LaunchOutcome { run, command, .. } = outcome;
        let has_report = record(self.scope(), &self.job, &command, &run, session)
            .inspect_err(|error| {
                tracing::error!(
                    error_kind = "diagnosis",
                    error = %error,
                    "game diagnosis could not be prepared"
                )
            })
            .unwrap_or(false);
        self.observation.record_run(run.exit, has_report);
        let outcome = match run.termination {
            GameTermination::Exited => LaunchOutcome::Exited,
            GameTermination::Stopped => LaunchOutcome::Stopped,
            GameTermination::StartupFailed(kind) => {
                return self.fail(LaunchFailure::StartupFailed(kind)).await;
            }
            GameTermination::Crashed(kind) => {
                return self.fail(LaunchFailure::Crashed(kind)).await;
            }
        };
        self.observation.finish_after_dispatch(outcome, None).await;
        Ok(())
    }
}

impl super::LaunchJob {
    fn diagnostic_cache(&self) -> std::io::Result<Option<axlauncher_content_index::Cache>> {
        self.instance
            .content_instance()
            .map(|instance| instance.read_cache())
            .transpose()
    }
}
