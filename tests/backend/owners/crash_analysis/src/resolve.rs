// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::tests::input;

#[test]
fn fabric_loader_rejection_on_stdout_explains_an_early_exit() {
    let console = [
        ConsoleRecord {
            stream: Stream::Stdout,
            level: Some("INFO".into()),
            logger: None,
            thread: None,
            text: "Loading Minecraft\nLoading Fabric".into(),
        },
        ConsoleRecord {
            stream: Stream::Stdout,
            level: Some("ERROR".into()),
            logger: None,
            thread: None,
            text: "Incompatible mods found!net.fabricmc.loader.impl.FormattedException: Some of your mods are incompatible with the game or each other!\n确定了一种可能的解决方法".into(),
        },
    ];
    let mut run = input(None);
    run.termination = GameTermination::StartupFailed(StartupFailure::ExitedBeforeReady);
    run.ready = false;
    run.console = &console;
    run.latest = Some("[12:00] [main/ERROR]: Incompatible mods found!");
    let analysis = analyze(&run);
    let finding = analysis
        .primary
        .expect("loader error should explain the exit");
    assert_eq!(finding.id, "incompatible-mods");
    assert_eq!(finding.actions, ["review-mods"]);
    assert_eq!(finding.evidence[0].log, Some(LogSource::Console));
    assert_eq!(finding.evidence[0].line, 3);
    assert_eq!(finding.evidence.len(), 2);
    assert!(analysis.secondary.is_empty());
    assert!(analysis.unrecognized.is_none());
}

#[test]
fn startup_loader_failures_keep_rule_order_and_yield_to_terminal_evidence() {
    let mut run = input(None);
    run.termination = GameTermination::StartupFailed(StartupFailure::ExitedBeforeReady);
    run.ready = false;
    run.latest = Some(include_str!(
        "../corpus/codex/Fabric/fabric-1-20-1-dependencies-wrong-version.txt"
    ));
    let analysis = analyze(&run);
    assert_eq!(analysis.primary.unwrap().id, "fabric-dependencies");
    assert_eq!(analysis.secondary.len(), 1);
    assert_eq!(analysis.secondary[0].id, "incompatible-mods");
    run.debug = Some("[12:01] [main/FATAL]: java.lang.OutOfMemoryError");
    let analysis = analyze(&run);
    assert_eq!(analysis.primary.unwrap().id, "out-of-memory");
    assert_eq!(analysis.secondary.len(), 2);
    run.debug = Some("[12:01] [main/FATAL]: unknown problem");
    let analysis = analyze(&run);
    assert!(analysis.primary.is_none());
    assert_eq!(analysis.secondary.len(), 2);
    assert_eq!(
        analysis.unrecognized.unwrap().terminal_location,
        Some((LogSource::Debug, 1))
    );
}

#[test]
fn incidental_startup_errors_and_runtime_loader_errors_remain_possible_causes() {
    let mut run = input(None);
    run.latest = Some("[12:00] [main/ERROR]: Incompatible mods found!");
    let runtime = analyze(&run);
    assert!(runtime.primary.is_none());
    assert_eq!(runtime.secondary[0].id, "incompatible-mods");
    run.ready = false;
    run.termination = GameTermination::StartupFailed(StartupFailure::ExitedBeforeReady);
    run.latest = Some("[12:00] [main/ERROR]: java.lang.OutOfMemoryError");
    let startup = analyze(&run);
    assert!(startup.primary.is_none());
    assert_eq!(startup.secondary[0].id, "out-of-memory");
}

#[test]
fn missing_entry_point_requires_a_jvm_diagnostic() {
    for message in [
        "Error: Could not find or load main class net.minecraft.client.main.Main",
        "错误: 找不到或无法加载主类 com.example.game.Main",
        "錯誤: 找不到或無法載入主要類別 com.example.game.Main",
    ] {
        let mut input = input(None);
        let record = ConsoleRecord {
            stream: Stream::Stderr,
            level: None,
            logger: None,
            thread: None,
            text: message.into(),
        };
        let console = [record.clone()];
        input.console = &console;
        let finding = analyze(&input).primary.unwrap();
        assert_eq!(finding.id, "missing-main-class");
        assert_eq!(finding.actions, ["repair-installation"]);
        assert_eq!(finding.evidence[0].log, Some(LogSource::Console));
        let chat = [ConsoleRecord {
            text: format!("[CHAT] {message}"),
            ..record.clone()
        }];
        input.console = &chat;
        assert!(analyze(&input).primary.is_none());
        let logged = [ConsoleRecord {
            level: Some("ERROR".into()),
            ..record
        }];
        input.console = &logged;
        assert!(analyze(&input).secondary.is_empty());
    }
}

#[test]
fn native_crash_points_at_the_problematic_frame_in_the_jvm_log() {
    let mut input = input(None);
    input.hs_err = Some("# Fatal error\r\n#\r\n# Problematic frame:\r\n# C  [nvoglv64.dll+0x123]");
    let finding = analyze(&input).primary.unwrap();
    assert_eq!(finding.id, "graphics-driver");
    assert_eq!(finding.evidence[0].line, 4);
}

#[test]
fn console_evidence_accounts_for_embedded_newlines_in_previous_records() {
    let record = |text: &str| ConsoleRecord {
        stream: Stream::Stderr,
        level: None,
        logger: None,
        thread: None,
        text: text.to_owned(),
    };
    let console = [
        record("starting\r\nloading\n"),
        record("Invalid maximum heap size"),
    ];
    let mut input = input(None);
    input.console = &console;
    let finding = analyze(&input).primary.unwrap();
    assert_eq!(finding.evidence[0].line, 4);
}

#[test]
fn fatal_log_evidence_keeps_the_source_across_duplicate_and_multiline_events() {
    let mut input = input(None);
    let crash = "begin\n[12:34:56] [main/FATAL]: launch failed\njava.lang.OutOfMemoryError: Java heap space\n  at a.b.C";
    input.latest = Some(crash);
    input.debug = Some(crash);
    let finding = analyze(&input).primary.unwrap();
    assert_eq!(finding.evidence[0].log, Some(LogSource::Latest));
    assert_eq!(finding.evidence[0].line, 3);
    assert_eq!(finding.evidence[0].line_in_event, 1);
    assert!(
        finding
            .evidence
            .iter()
            .any(|item| item.log == Some(LogSource::Debug))
    );
    input.latest = None;
    input.debug = Some("[12:34:56] [main/FATAL]: unknown problem\n  at a.b.C");
    let details = analyze(&input).unrecognized.unwrap();
    assert_eq!(details.terminal_location, Some((LogSource::Debug, 1)));
}

#[test]
fn unknown_fatal_event_points_at_its_innermost_exception_without_discarding_context() {
    let mut run = input(None);
    let event = "Encountered an unexpected exception\njava.lang.RuntimeException: failed\n  at a.b.C\nCaused by: example.UnknownException: no source";
    let log = format!("start\n[12:34:56] [main/FATAL]: {event}");
    run.latest = Some(&log);
    let details = analyze(&run).unrecognized.unwrap();
    assert_eq!(details.terminal_location, Some((LogSource::Latest, 5)));
    assert_eq!(details.line_in_event, 3);
    assert_eq!(details.terminal_exception.as_deref(), Some(event));
}

#[test]
fn long_fatal_events_locate_the_last_cause_beyond_the_excerpt() {
    let mut run = input(None);
    let event = format!(
        "example.OuterException: failed\n{}\nCaused by: example.InnerException: detail",
        "堆栈".repeat(400)
    );
    let log = format!("start\n[12:34:56] [main/FATAL]: {event}");
    run.latest = Some(&log);
    let details = analyze(&run).unrecognized.unwrap();
    assert_eq!(details.terminal_location, Some((LogSource::Latest, 4)));
    assert_eq!(details.line_in_event, 2);
    assert_eq!(
        details.terminal_excerpt.as_deref(),
        Some("Caused by: example.InnerException: detail")
    );
    assert!(details.terminal_exception.unwrap().chars().count() <= 500);
}

#[test]
fn recent_errors_do_not_absorb_skipped_events_or_displace_a_fatal_cause() {
    let mut latest = String::from(
        "[12:00] [main/FATAL]: failed to load\njava.lang.OutOfMemoryError: Java heap space\n[12:01] [main/INFO]: waiting\nignored continuation\n",
    );
    latest.push_str(&"[12:02] [main/ERROR]: could not shut down\n".repeat(8100));
    let mut run = input(None);
    run.latest = Some(&latest);
    let finding = analyze(&run).primary.unwrap();
    assert_eq!(finding.id, "out-of-memory");
    assert_eq!(finding.evidence[0].line, 2);
    assert!(!finding.evidence[0].text.contains("waiting"));
}
