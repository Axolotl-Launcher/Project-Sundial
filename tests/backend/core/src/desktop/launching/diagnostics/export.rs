// SPDX-FileCopyrightText: 2026 Axolotl Team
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
        "args": ["C:\\Users\\Sample\\game", "192.168.1.20", "0123456789abcdef0123456789abcdef"],
    });
    let mut counts = RedactionCounts::default();
    redact_json(&redactor, &mut document, &mut counts);
    assert_eq!(
        document["players"]["[player]"]["refreshToken"],
        "[redacted]"
    );
    assert_eq!(
        document["args"],
        serde_json::json!(["[user-path]\\game", "[ip]", "[player]"])
    );
    assert_eq!(
        (counts.tokens, counts.user_paths, counts.ips, counts.player),
        (1, 1, 1, 2)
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
            content: "ModLauncher running: [--accessToken, older-credential]".to_owned(),
        }],
        redactor: axlauncher_crash_analysis::Redactor::new()
            .unwrap()
            .with_secrets(vec!["current-credential".to_owned()]),
        notices: Vec::new(),
    };
    let expected = "ModLauncher running: [--accessToken, [redacted]]";
    let share = redacted_files(&report, |name| name.starts_with("logs/")).unwrap();
    assert_eq!(share[0].0.content, expected);
    use crate::desktop::log_share::{Provider, prepare_mclogs};
    let preview = prepare_mclogs(&report, "latest.log").unwrap();
    assert_eq!(preview.provider(), Provider::McLogs);
    assert_eq!(preview.content("logs/latest.log"), Some(expected));
    assert_eq!(preview.files().count(), 1);
    assert_eq!(preview.metadata().count(), 0);
    assert!(preview.counts().tokens > 0);
    assert!(prepare_mclogs(&report, "analysis.json").is_err());
    let previews = report.log_previews();
    assert_eq!(previews.len(), 1);
    assert_eq!(previews[0].name, "latest.log");
    assert_eq!(previews[0].text, expected);
    assert_eq!(previews[0].evidence_line, None);
    let path = root.path().join("diagnostics.zip");
    export(&report, &path).unwrap();
    let mut entries = zip::ZipArchive::new(std::fs::File::open(&path).unwrap()).unwrap();
    let mut text = String::new();
    std::io::Read::read_to_string(&mut entries.by_name("logs/latest.log").unwrap(), &mut text)
        .unwrap();
    assert_eq!(text, expected);
}

#[test]
fn crash_dialog_matches_the_evidence_content_in_the_correct_snapshot() {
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
    assert_eq!(analysis.primary.as_ref().unwrap().id, "out-of-memory");
    let entries = [
        ("logs/console.log", "starting\nloading\nother error"),
        ("logs/crash-report.txt", crash),
        ("logs/debug.log", "  \n"),
        ("versions/1.21.json", "{}"),
    ]
    .map(|(name, content)| BundleEntry {
        name: name.into(),
        content: content.into(),
    })
    .into();
    let report = RunReport {
        analysis,
        termination,
        console_log: "console.log".into(),
        version: "1.21".into(),
        entries,
        redactor: Redactor::new().unwrap(),
        notices: Vec::new(),
    };
    let logs = report.log_previews();
    assert_eq!(logs.len(), 2);
    assert_eq!(logs[0].evidence_line, None);
    assert_eq!(logs[1].name, "crash-report.txt");
    assert_eq!(logs[1].evidence_line, Some(3));
}
