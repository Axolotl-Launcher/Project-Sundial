// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use crate::{
    Analysis, AnalysisInput, Confidence, CrashReport, Evidence, Finding, JvmFatalError, LogEvent,
    LogSource, SourceKind, Unrecognized, analyzers, rules,
};
use axlauncher_spi::game::{ConsoleRecord, GameTermination, StartupFailure, Stream};
use std::collections::VecDeque;

const EVIDENCE_LIMIT: usize = 8000;
const EVIDENCE_TEXT_LIMIT: usize = 500;

// no-trace: pure rule matching on captured launch evidence without I/O or trace context.
pub fn analyze(input: &AnalysisInput<'_>) -> Analysis {
    if !matches!(
        input.termination,
        GameTermination::StartupFailed(_) | GameTermination::Crashed(_)
    ) {
        return Analysis::default();
    }
    let report = CrashReport::parse(input.report.unwrap_or_default());
    let (evidence, fatal) = evidence(input, &report);
    let unknown = || unknown(&report, &evidence, fatal);
    let Ok(rules) = rules::rules() else {
        return Analysis {
            unrecognized: Some(unknown()),
            ..Default::default()
        };
    };
    let mut candidates = Vec::new();
    for rule in rules {
        match_rule(rule, &evidence, &mut candidates);
    }
    candidates.sort_by_key(|(rank, priority, finding)| {
        (
            std::cmp::Reverse(*rank),
            std::cmp::Reverse(*priority),
            finding.id,
        )
    });
    let mut findings: Vec<Finding> = Vec::new();
    for (_, _, finding) in candidates {
        merge(&mut findings, finding);
    }
    analyzers::refine(input.mods, &mut findings);
    let loader_exit = matches!(
        input.termination,
        GameTermination::StartupFailed(StartupFailure::ExitedBeforeReady)
    ) && !evidence
        .iter()
        .any(|item| item.source == SourceKind::TerminalException);
    let primary = findings
        .iter()
        .position(|finding| {
            finding
                .evidence
                .iter()
                .any(|evidence| evidence.source != SourceKind::LogEventError)
                || (loader_exit && analyzers::is_dependency_finding(finding.id))
        })
        .map(|position| findings.remove(position));
    Analysis {
        unrecognized: primary.is_none().then(unknown),
        primary,
        secondary: findings,
    }
}

fn match_rule(
    rule: &'static rules::Rule,
    evidence: &[Evidence],
    candidates: &mut Vec<(u8, u32, Finding)>,
) {
    for item in evidence
        .iter()
        .filter(|item| rule.scopes.contains(&item.source))
    {
        let Some(captures) = rule.pattern.captures(&item.text) else {
            continue;
        };
        if rule
            .excludes
            .iter()
            .any(|pattern| pattern.is_match(&item.text))
            || !rule
                .requires
                .iter()
                .all(|pattern| evidence.iter().any(|item| pattern.is_match(&item.text)))
        {
            continue;
        }
        let mut matched = item.clone();
        if let Some(hit) = captures.get(0) {
            matched.line_in_event = item.text[..hit.start()].matches('\n').count();
            matched.line += matched.line_in_event;
        }
        let captures = rule
            .pattern
            .capture_names()
            .flatten()
            .filter_map(|name| {
                captures
                    .name(name)
                    .map(|value| (name.to_owned(), excerpt(value.as_str())))
            })
            .collect();
        candidates.push((
            rank(item.source),
            rule.definition.priority,
            Finding {
                id: &rule.definition.id,
                confidence: if item.source == SourceKind::LogEventError {
                    Confidence::Medium
                } else {
                    rule.definition.confidence
                },
                captures,
                mods: Vec::new(),
                actions: rule.definition.actions.clone(),
                evidence: vec![matched],
                title_key: &rule.definition.title_key,
                body_key: &rule.definition.body_key,
            },
        ));
    }
}

struct ErrorLog {
    source: LogSource,
    fatal: Option<LogEvent>,
    recent: VecDeque<LogEvent>,
}

fn error_log(source: LogSource, text: Option<&str>) -> ErrorLog {
    let mut recent = VecDeque::new();
    let mut fatal = None;
    for event in LogEvent::errors(text.unwrap_or_default()) {
        if event.level == "FATAL" {
            fatal = Some(event.clone());
        }
        if recent.len() == EVIDENCE_LIMIT {
            recent.pop_front();
        }
        recent.push_back(event);
    }
    ErrorLog {
        source,
        fatal,
        recent,
    }
}

fn evidence(input: &AnalysisInput<'_>, report: &CrashReport) -> (Vec<Evidence>, Option<FatalLine>) {
    let mut evidence = report_evidence(report);
    if let Some((line, frame)) = JvmFatalError::frame(input.hs_err.unwrap_or_default()) {
        push(
            &mut evidence,
            SourceKind::HsErrFrame,
            Some(LogSource::HsErr),
            line,
            frame,
        );
    }
    let logs = [
        error_log(LogSource::Latest, input.latest),
        error_log(LogSource::Debug, input.debug),
    ];
    let console = console_lines(input.console);
    let fatal = if report.terminal_exception().is_none() {
        push_fatal(&mut evidence, &logs, &console)
    } else {
        None
    };
    push_console(&mut evidence, &console, input.ready);
    for log in logs.iter().rev() {
        for event in log.recent.iter().rev() {
            push(
                &mut evidence,
                SourceKind::LogEventError,
                Some(log.source),
                event.line,
                &event.message,
            );
        }
    }
    push(
        &mut evidence,
        SourceKind::Exit,
        None,
        0,
        &format!("{:?} {:?}", input.termination, input.exit),
    );
    (evidence, fatal)
}

fn console_lines(console: &[ConsoleRecord]) -> Vec<(usize, &ConsoleRecord)> {
    let mut line = 1;
    console
        .iter()
        .map(|record| {
            let start = line;
            line += 1 + record.text.matches('\n').count();
            (start, record)
        })
        .collect()
}

fn report_evidence(report: &CrashReport) -> Vec<Evidence> {
    let mut evidence = Vec::new();
    if let Some(terminal) = report.terminal_exception() {
        push(
            &mut evidence,
            SourceKind::TerminalException,
            Some(LogSource::CrashReport),
            terminal.line,
            &format!("{}: {}", terminal.class, terminal.message),
        );
    }
    for cause in report.exceptions() {
        push(
            &mut evidence,
            SourceKind::ExceptionChain,
            Some(LogSource::CrashReport),
            cause.line,
            &format!("{}: {}", cause.class, cause.message),
        );
    }
    for (line, detail) in &report.details {
        push(
            &mut evidence,
            SourceKind::ReportDetails,
            Some(LogSource::CrashReport),
            *line,
            detail,
        );
    }
    evidence
}

fn push_console(evidence: &mut Vec<Evidence>, console: &[(usize, &ConsoleRecord)], ready: bool) {
    for &(line, record) in console.iter().rev() {
        if record.stream == Stream::Stderr && record.level.is_none() {
            push(
                evidence,
                SourceKind::JvmStderr,
                Some(LogSource::Console),
                line,
                &record.text,
            );
        }
        if !ready
            && record.stream == Stream::Stdout
            && record.level.is_none()
            && ((record
                .text
                .starts_with("Could not reserve enough space for ")
                && record.text.ends_with(" object heap"))
                || record.text.starts_with("Invalid maximum heap size"))
        {
            push(
                evidence,
                SourceKind::JvmInitialization,
                Some(LogSource::Console),
                line,
                &record.text,
            );
        }
        if matches!(record.level.as_deref(), Some("ERROR" | "FATAL")) {
            push(
                evidence,
                SourceKind::LogEventError,
                Some(LogSource::Console),
                line,
                &record.text,
            );
        }
    }
}

struct FatalLine {
    offset: usize,
    text: String,
}

fn excerpt(text: &str) -> String {
    text.chars().take(EVIDENCE_TEXT_LIMIT).collect()
}

fn push_fatal(
    evidence: &mut Vec<Evidence>,
    logs: &[ErrorLog],
    console: &[(usize, &ConsoleRecord)],
) -> Option<FatalLine> {
    if evidence.len() >= EVIDENCE_LIMIT {
        return None;
    }
    let (source, line, text) = logs
        .iter()
        .find_map(|log| {
            let event = log.fatal.as_ref()?;
            Some((log.source, event.line, event.message.as_str()))
        })
        .or_else(|| {
            let &(line, record) = console
                .iter()
                .rfind(|(_, record)| record.level.as_deref() == Some("FATAL"))?;
            Some((LogSource::Console, line, record.text.as_str()))
        })?;
    let fatal = if text.contains('\n') {
        CrashReport::parse(text)
            .terminal_exception()
            .and_then(|error| {
                let offset = error.line - 1;
                Some(FatalLine {
                    offset,
                    text: excerpt(text.lines().nth(offset)?),
                })
            })
    } else {
        None
    };
    push(
        evidence,
        SourceKind::TerminalException,
        Some(source),
        line,
        text,
    );
    fatal
}

fn push(
    evidence: &mut Vec<Evidence>,
    source: SourceKind,
    log: Option<LogSource>,
    line: usize,
    text: &str,
) {
    if evidence.len() >= EVIDENCE_LIMIT {
        return;
    }
    evidence.push(Evidence {
        source,
        log,
        line,
        line_in_event: 0,
        text: excerpt(text),
    });
}

fn rank(source: SourceKind) -> u8 {
    match source {
        SourceKind::TerminalException => 6,
        SourceKind::HsErrFrame => 5,
        SourceKind::JvmInitialization | SourceKind::JvmStderr => 4,
        SourceKind::ExceptionChain | SourceKind::ReportDetails => 3,
        SourceKind::Exit => 2,
        SourceKind::LogEventError => 1,
    }
}
fn unknown(report: &CrashReport, evidence: &[Evidence], fatal: Option<FatalLine>) -> Unrecognized {
    let terminal = evidence
        .iter()
        .find(|item| item.source == SourceKind::TerminalException);
    let line_in_event = fatal.as_ref().map_or(0, |line| line.offset);
    Unrecognized {
        terminal_excerpt: fatal.map(|line| line.text),
        terminal_exception: terminal.map(|item| item.text.clone()),
        terminal_location: terminal.and_then(|item| Some((item.log?, item.line + line_in_event))),
        line_in_event,
        suspected_mods: report.suspected_mods.clone(),
    }
}
fn merge(findings: &mut Vec<Finding>, finding: Finding) {
    let Some(previous) = findings
        .iter_mut()
        .find(|previous| previous.id == finding.id)
    else {
        findings.push(finding);
        return;
    };
    for capture in finding.captures {
        if previous.captures.len() < 12 && !previous.captures.contains(&capture) {
            previous.captures.push(capture);
        }
    }
    for item in finding.evidence {
        if previous.evidence.len() < 8 && !previous.evidence.contains(&item) {
            previous.evidence.push(item);
        }
    }
}

#[cfg(test)]
#[path = "../../../../tests/backend/owners/crash_analysis/src/resolve.rs"]
mod tests;
