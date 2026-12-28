// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::{LaunchAttempt, LaunchFailure, LaunchOutcome};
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
        self.entries
            .iter()
            .filter_map(|entry| self.preview(&entry.name, &entry.content))
            .collect()
    }

    fn preview(&self, name: &str, content: &str) -> Option<LogPreview> {
        let name = name.strip_prefix("logs/")?;
        if content.trim().is_empty() {
            return None;
        }
        Some(LogPreview {
            name: name.to_owned(),
            text: self.redact_text(content),
            evidence_line: self.evidence_line(content),
        })
    }

    fn evidence_line(&self, content: &str) -> Option<usize> {
        // Several snapshots can contain the same line number.
        let evidence = self.analysis.primary.as_ref()?.evidence.first()?;
        let line = content.lines().nth(evidence.line.checked_sub(1)?)?;
        let needle = evidence.text.trim().trim_end_matches(':');
        (!needle.is_empty() && line.contains(needle)).then_some(evidence.line)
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

impl LaunchAttempt {
    pub(super) async fn complete_run(
        &mut self,
        outcome: axlauncher_launch::LaunchOutcome,
        session: &Session,
    ) -> Result<(), LaunchFailure> {
        let axlauncher_launch::LaunchOutcome { run, command, .. } = outcome;
        if let Some(observation) = self.observation.as_mut() {
            let has_report = record(observation.scope(), &self.job, &command, &run, session)
                .inspect_err(
                    |error| tracing::error!(%error, "game diagnosis could not be prepared"),
                )
                .unwrap_or(false);
            observation.record_run(run.exit, has_report);
        }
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
        self.finish_after_dispatch(outcome, None).await;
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
