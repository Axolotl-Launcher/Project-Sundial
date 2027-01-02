// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn exported_json_redacts_object_keys_and_credential_fields() {
    let redactor = axlauncher_crash_analysis::Redactor::new()
        .unwrap()
        .with_identity("PlayerName", "0123456789abcdef0123456789abcdef", None)
        .unwrap();
    let mut document = serde_json::json!({
        "players": {"PlayerName": {"refreshToken": "unknown-secret"}},
        "headers": {"authorization": "Bearer sample", "X-API-Key": "another"},
        "access_token": "sample",
        "args": ["C:\\Users\\Sample\\game", "192.168.1.20", "0123456789abcdef0123456789abcdef"],
    });
    let mut counts = RedactionCounts::default();
    redact_json(&redactor, &mut document, &mut counts);
    assert_eq!(
        document["players"]["[player]"]["refreshToken"],
        "[redacted]"
    );
    assert_eq!(document["access_token"], "[redacted]");
    assert_eq!(document["headers"]["authorization"], "[redacted]");
    assert_eq!(document["headers"]["X-API-Key"], "[redacted]");
    assert_eq!(
        document["args"],
        serde_json::json!(["[user-path]\\game", "[ip]", "[player]"])
    );
    assert_eq!(
        (counts.tokens, counts.user_paths, counts.ips, counts.player),
        (4, 1, 1, 2)
    );
}

#[test]
fn export_and_share_use_the_same_redaction_for_comma_separated_tokens() {
    use axlauncher_spi::game::{GameTermination, StartupFailure};
    let root = tempfile::tempdir().unwrap();
    let report = RunReport {
        analysis: axlauncher_crash_analysis::Analysis::default(),
        termination: GameTermination::StartupFailed(StartupFailure::JvmInit),
        console_log: root.path().join("console.log"),
        version: "1.21".to_owned(),
        entries: vec![BundleEntry {
            name: "logs/latest.log".to_owned(),
            content: "ModLauncher running: [--accessToken, older-credential]\nAuthorization: DPoP example".to_owned(),
        }],
        redactor: axlauncher_crash_analysis::Redactor::new()
            .unwrap()
            .with_secrets(vec!["current-credential".to_owned()]),
        notices: Vec::new(),
    };
    let expected = "ModLauncher running: [--accessToken, [redacted]]\nAuthorization: [redacted]";
    let share = redacted_files(&report, |name| name.starts_with("logs/")).unwrap();
    assert_eq!(share[0].0.content, expected);
    use crate::desktop::log_share::{Provider, prepare_mclogs};
    let local = report.log_preview("latest.log").unwrap();
    let preview = prepare_mclogs(&local).unwrap();
    assert_eq!(preview.provider(), Provider::McLogs);
    assert_eq!(preview.content("logs/latest.log"), Some(expected));
    assert_eq!(preview.files().count(), 1);
    assert_eq!(preview.metadata().count(), 0);
    assert!(preview.counts().tokens > 0);
    assert!(report.log_preview("analysis.json").is_none());
    assert_eq!(report.log_names().collect::<Vec<_>>(), ["latest.log"]);
    assert!(!report.has_console_output());
    assert_eq!(local.name, "latest.log");
    assert_eq!(local.text(), expected);
    assert_eq!(report.primary_location(), None);
    let path = root.path().join("diagnostics.zip");
    export(&report, &path).unwrap();
    let mut entries = zip::ZipArchive::new(std::fs::File::open(&path).unwrap()).unwrap();
    let mut text = String::new();
    std::io::Read::read_to_string(&mut entries.by_name("logs/latest.log").unwrap(), &mut text)
        .unwrap();
    assert_eq!(text, expected);
}

fn duplicate_evidence_report() -> RunReport {
    use axlauncher_crash_analysis::{AnalysisInput, Redactor, analyze};
    use axlauncher_spi::game::{CrashKind, ExitStatusFacts, GameTermination};
    let termination = GameTermination::Crashed(CrashKind::Report);
    let crash = "---- Minecraft Crash Report ----\nDescription: Initializing game\njava.lang.OutOfMemoryError: Java heap space";
    let analysis = analyze(&AnalysisInput {
        exit: ExitStatusFacts {
            code: Some(-1),
            signal: None,
        },
        termination,
        ready: true,
        console: &[],
        report: Some(crash),
        hs_err: None,
        latest: None,
        debug: None,
        mods: &[],
    });
    let entries = [
        (
            "logs/console.log",
            "starting\nloading\njava.lang.OutOfMemoryError: Java heap space",
        ),
        ("logs/crash-report.txt", crash),
        ("logs/debug.log", "  \n"),
        ("versions/1.21.json", "{}"),
    ]
    .map(|(name, content)| BundleEntry {
        name: name.into(),
        content: content.into(),
    })
    .into();
    RunReport {
        analysis,
        termination,
        console_log: "console.log".into(),
        version: "1.21".into(),
        entries,
        redactor: Redactor::new().unwrap(),
        notices: Vec::new(),
    }
}

#[test]
fn crash_dialog_matches_the_evidence_content_in_the_correct_snapshot() {
    let report = duplicate_evidence_report();
    let primary = report.analysis().primary.as_ref().unwrap();
    assert_eq!(primary.id, "out-of-memory");
    let excerpt = report.evidence_excerpt(primary).unwrap();
    assert!(excerpt.contains("OutOfMemoryError"));
    assert_eq!(excerpt.lines().count(), 1);
    assert_eq!(report.primary_excerpt(), Some(excerpt));
    assert_eq!(
        report.log_names().collect::<Vec<_>>(),
        ["console.log", "crash-report.txt"]
    );
    assert!(report.log_preview("debug.log").is_none());
    assert!(report.log_preview("versions/1.21.json").is_none());
    assert!(report.log_preview("../console.log").is_none());
    assert!(report.has_console_output());
    let location = report.primary_location().unwrap();
    assert_eq!(location.name, "crash-report.txt");
    assert_eq!(location.line, 3);
    let log = report.log_preview(location.name).unwrap();
    assert_eq!(
        log.text().lines().nth(location.line - 1),
        report.primary_excerpt().as_deref()
    );
}

#[test]
fn unrecognized_exception_and_log_preview_show_the_same_redacted_line() {
    for lead in ["Failure".to_owned(), "long ".repeat(140)] {
        check_unknown_excerpt(&lead);
    }
}

fn check_unknown_excerpt(lead: &str) {
    use axlauncher_crash_analysis::{AnalysisInput, Redactor, analyze};
    use axlauncher_spi::game::{CrashKind, ExitStatusFacts, GameTermination};
    let termination = GameTermination::Crashed(CrashKind::AbnormalExit);
    let log = format!(
        "[10:10] [main/FATAL]: {lead}\nexample.UnknownException: access_token=fake-value /home/Alice"
    );
    let report = RunReport {
        analysis: analyze(&AnalysisInput {
            exit: ExitStatusFacts {
                code: Some(1),
                signal: None,
            },
            termination,
            ready: true,
            console: &[],
            report: None,
            hs_err: None,
            latest: Some(&log),
            debug: None,
            mods: &[],
        }),
        termination,
        console_log: "console.log".into(),
        version: "1.21".into(),
        entries: vec![BundleEntry {
            name: "logs/latest.log".into(),
            content: log,
        }],
        redactor: Redactor::new().unwrap(),
        notices: Vec::new(),
    };
    assert!(report.analysis().primary.is_none());
    let excerpt = report.primary_excerpt().unwrap();
    assert_eq!(
        excerpt,
        "example.UnknownException: access_token=[redacted] [user-path]"
    );
    let location = report.primary_location().unwrap();
    assert_eq!(location.name, "latest.log");
    assert_eq!(location.line, 2);
    let preview = report.log_preview(location.name).unwrap();
    assert_eq!(preview.text().lines().nth(1), Some(excerpt.as_str()));
}

#[test]
fn large_local_logs_block_mclogs_before_consent_and_remain_readable() {
    use crate::desktop::log_share::{Failure, prepare_mclogs};
    use axlauncher_spi::game::{CrashKind, GameTermination};
    let contents = "line\n".repeat(25_001);
    let report = RunReport {
        analysis: axlauncher_crash_analysis::Analysis::default(),
        termination: GameTermination::Crashed(CrashKind::AbnormalExit),
        console_log: "console.log".into(),
        version: "1.21".into(),
        entries: vec![BundleEntry {
            name: "logs/latest.log".into(),
            content: contents.clone(),
        }],
        redactor: axlauncher_crash_analysis::Redactor::new().unwrap(),
        notices: Vec::new(),
    };
    let local = report.log_preview("latest.log").unwrap();
    assert!(matches!(prepare_mclogs(&local), Err(Failure::McLogsLimit)));
    assert_eq!(local.text(), contents);
}

#[test]
fn json_and_log_redaction_agree_on_credential_field_spellings() {
    let redactor = axlauncher_crash_analysis::Redactor::new().unwrap();
    for key in [
        "clientSecret",
        "CLIENT_SECRET",
        "client-token",
        "refreshToken",
        "access-token",
        "Auth_Token",
        "session_token",
        "identityToken",
        "idToken",
        "X-API-Key",
        "api_key",
        "xToken",
    ] {
        let mut value = serde_json::json!({ (key): "sample-value", "tokenCount": 3 });
        let (log, count) = redactor.redact(&value.to_string());
        let mut exported = RedactionCounts::default();
        redact_json(&redactor, &mut value, &mut exported);
        assert_eq!(value[key], "[redacted]", "{key}");
        assert_eq!(value["tokenCount"], 3);
        assert_eq!(log, value.to_string());
        assert_eq!((count.tokens, exported.tokens), (1, 1));
    }
}
