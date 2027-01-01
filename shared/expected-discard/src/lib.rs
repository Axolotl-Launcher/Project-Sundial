// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

#![forbid(unsafe_code)]

use std::sync::atomic::{AtomicU64, Ordering};

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum DiscardReason {
    ReceiverGone,
    EntityGone,
    BestEffortCleanup,
    WakeAlreadyPending,
    ObserverPanicked,
    InfallibleFormat,
    CredentialStripUnsupported,
    BestEffortTimeout,
    WatchSenderGone,
    ScoreSaturated,
    EventPublishBestEffort,
    CacheWriteBestEffort,
    BackgroundTaskFailed,
}

impl DiscardReason {
    pub const ALL: [DiscardReason; 13] = [
        DiscardReason::ReceiverGone,
        DiscardReason::EntityGone,
        DiscardReason::BestEffortCleanup,
        DiscardReason::WakeAlreadyPending,
        DiscardReason::ObserverPanicked,
        DiscardReason::InfallibleFormat,
        DiscardReason::CredentialStripUnsupported,
        DiscardReason::BestEffortTimeout,
        DiscardReason::WatchSenderGone,
        DiscardReason::ScoreSaturated,
        DiscardReason::EventPublishBestEffort,
        DiscardReason::CacheWriteBestEffort,
        DiscardReason::BackgroundTaskFailed,
    ];

    pub const fn code(self) -> &'static str {
        match self {
            DiscardReason::ReceiverGone => "receiver_gone",
            DiscardReason::EntityGone => "entity_gone",
            DiscardReason::BestEffortCleanup => "best_effort_cleanup",
            DiscardReason::WakeAlreadyPending => "wake_already_pending",
            DiscardReason::ObserverPanicked => "observer_panicked",
            DiscardReason::InfallibleFormat => "infallible_format",
            DiscardReason::CredentialStripUnsupported => "credential_strip_unsupported",
            DiscardReason::BestEffortTimeout => "best_effort_timeout",
            DiscardReason::WatchSenderGone => "watch_sender_gone",
            DiscardReason::ScoreSaturated => "score_saturated",
            DiscardReason::EventPublishBestEffort => "event_publish_best_effort",
            DiscardReason::CacheWriteBestEffort => "cache_write_best_effort",
            DiscardReason::BackgroundTaskFailed => "background_task_failed",
        }
    }

    const fn index(self) -> usize {
        match self {
            DiscardReason::ReceiverGone => 0,
            DiscardReason::EntityGone => 1,
            DiscardReason::BestEffortCleanup => 2,
            DiscardReason::WakeAlreadyPending => 3,
            DiscardReason::ObserverPanicked => 4,
            DiscardReason::InfallibleFormat => 5,
            DiscardReason::CredentialStripUnsupported => 6,
            DiscardReason::BestEffortTimeout => 7,
            DiscardReason::WatchSenderGone => 8,
            DiscardReason::ScoreSaturated => 9,
            DiscardReason::EventPublishBestEffort => 10,
            DiscardReason::CacheWriteBestEffort => 11,
            DiscardReason::BackgroundTaskFailed => 12,
        }
    }
}

static COUNTS: [AtomicU64; DiscardReason::ALL.len()] = [const { AtomicU64::new(0) }; 13];

pub fn discard_expected<T, E>(result: Result<T, E>, reason: DiscardReason) {
    if result.is_err() {
        let counter = &COUNTS[reason.index()];
        match counter.try_update(Ordering::Relaxed, Ordering::Relaxed, |count| {
            Some(count.saturating_add(1))
        }) {
            Ok(_previous) | Err(_previous) => {}
        }
    }
}

pub fn discard_count(reason: DiscardReason) -> u64 {
    COUNTS[reason.index()].load(Ordering::Relaxed)
}

pub fn discard_counts() -> [(DiscardReason, u64); DiscardReason::ALL.len()] {
    DiscardReason::ALL.map(|reason| (reason, discard_count(reason)))
}

#[cfg(test)]
#[path = "../../../tests/shared/expected-discard/src/lib.rs"]
mod tests;
