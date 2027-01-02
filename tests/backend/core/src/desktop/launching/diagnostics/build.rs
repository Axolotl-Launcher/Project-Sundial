// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::{RunArtifacts, log_entries};
use axlauncher_spi::game::{ConsoleRecord, Stream};

fn record(stream: Stream, text: &str) -> ConsoleRecord {
    ConsoleRecord {
        stream,
        level: None,
        thread: None,
        logger: None,
        text: text.to_owned(),
    }
}

#[test]
fn empty_streams_do_not_create_shareable_logs_or_shift_real_evidence() {
    let mut artifacts = RunArtifacts {
        console: vec![record(Stream::Stdout, ""), record(Stream::Stderr, "  ")],
        crash_report: None,
        jvm_fatal_error: None,
        latest_log: Some(" \r\n ".into()),
        debug_log: None,
        started: std::time::SystemTime::UNIX_EPOCH,
    };
    assert!(log_entries(&artifacts).is_empty());

    artifacts.latest_log = Some("first\nsecond".into());
    let logs = log_entries(&artifacts);
    assert_eq!(logs.len(), 1);
    assert_eq!(logs[0].name, "logs/latest.log");

    artifacts.console.push(record(Stream::Stderr, "failure"));
    let logs = log_entries(&artifacts);
    assert_eq!(logs.len(), 2);
    assert_eq!(logs[0].name, "logs/console.log");
    assert_eq!(logs[0].content.lines().nth(2), Some("[Stderr] failure"));
}
