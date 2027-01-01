// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

#![forbid(unsafe_code)]

use std::sync::atomic::{AtomicU64, Ordering};

macro_rules! discard_reasons {
    ($($variant:ident => $code:literal),+ $(,)?) => {
        #[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
        pub enum DiscardReason {
            $($variant),+
        }

        impl DiscardReason {
            pub const ALL: [DiscardReason; [$(stringify!($variant)),+].len()] = [
                $(DiscardReason::$variant),+
            ];

            pub const fn code(self) -> &'static str {
                match self {
                    $(DiscardReason::$variant => $code),+
                }
            }

            const fn index(self) -> usize {
                let mut index = 0;
                let mut found = usize::MAX;
                $(
                    if matches!(self, DiscardReason::$variant) {
                        found = index;
                    }
                    index += 1;
                )+
                found
            }
        }
    };
}

discard_reasons! {
    ReceiverGone => "receiver_gone",
    EntityGone => "entity_gone",
    BestEffortCleanup => "best_effort_cleanup",
    WakeAlreadyPending => "wake_already_pending",
    ObserverPanicked => "observer_panicked",
    InfallibleFormat => "infallible_format",
    CredentialStripUnsupported => "credential_strip_unsupported",
    BestEffortTimeout => "best_effort_timeout",
    WatchSenderGone => "watch_sender_gone",
    ScoreSaturated => "score_saturated",
    EventPublishBestEffort => "event_publish_best_effort",
    CacheWriteBestEffort => "cache_write_best_effort",
    BackgroundTaskFailed => "background_task_failed",
    QueueFull => "queue_full",
    LogWriteBestEffort => "log_write_best_effort",
}

static COUNTS: [AtomicU64; DiscardReason::ALL.len()] =
    [const { AtomicU64::new(0) }; DiscardReason::ALL.len()];

pub fn discard_expected<T, E>(result: Result<T, E>, reason: DiscardReason) {
    if result.is_err() {
        let counter = &COUNTS[reason.index()];
        loop {
            match counter.try_update(Ordering::Relaxed, Ordering::Relaxed, |count| {
                Some(count.saturating_add(1))
            }) {
                Ok(_previous) => break,
                Err(current) if current == u64::MAX => break,
                Err(_current) => {}
            }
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
