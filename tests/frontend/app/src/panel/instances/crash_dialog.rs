// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::{Attempt, Launch, LaunchOutcome};
use axlauncher_core::desktop::{
    launching::{CrashKind, ExitStatusFacts, StartupFailure},
    settings::LauncherLanguage::English,
};

#[test]
fn startup_failures_use_the_startup_guide_and_preserve_exit_codes() {
    let kind = StartupFailure::JvmInit;
    let attempt = Attempt::new(None, LaunchOutcome::StartupFailed(kind));
    assert!(attempt.startup());
    let status = Launch::StartupFailed {
        kind,
        exit: Some(ExitStatusFacts {
            code: Some(1),
            signal: None,
        }),
    };
    let message = status.message(English);
    assert!(message.contains(crate::i18n::text(English, "launch.startup-failed.jvm-init")));
    assert!(message.ends_with("Exit code 1"));
    assert_eq!(status.exit_detail(English).as_deref(), Some("Exit code 1"));
}

#[test]
fn runtime_crashes_include_their_classification_and_signal_or_windows_code() {
    let kind = CrashKind::Native;
    let attempt = Attempt::new(None, LaunchOutcome::Crashed(kind));
    assert!(!attempt.startup());
    for (code, signal, detail) in [
        (Some(-1_073_741_819), None, "Exit code 0xC0000005"),
        (Some(-1), None, "Exit code -1"),
        (None, Some(11), "Terminated by signal 11."),
    ] {
        let status = Launch::Crashed {
            kind,
            exit: Some(ExitStatusFacts { code, signal }),
        };
        let message = status.message(English);
        assert!(message.contains(crate::i18n::text(English, "launch.crashed.native")));
        assert!(message.ends_with(detail), "{message}");
        assert_eq!(status.exit_detail(English).as_deref(), Some(detail));
    }
}
