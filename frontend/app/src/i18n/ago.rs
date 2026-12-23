// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::{interpolate, tr};
use axlauncher_ui::App;
use std::time::{SystemTime, UNIX_EPOCH};

const MINUTE: u64 = 60;
const HOUR: u64 = 60 * MINUTE;
const DAY: u64 = 24 * HOUR;

/// How long ago something happened, in the largest unit that fits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Ago {
    Never,
    JustNow,
    Minutes(u64),
    Hours(u64),
    Yesterday,
    Days(u64),
}

impl Ago {
    pub(crate) fn since(last: Option<u64>, now: u64) -> Self {
        let Some(last) = last else {
            return Self::Never;
        };
        let elapsed = now.saturating_sub(last);
        match elapsed {
            0..MINUTE => Self::JustNow,
            MINUTE..HOUR => Self::Minutes(elapsed / MINUTE),
            HOUR..DAY => Self::Hours(elapsed / HOUR),
            _ if elapsed < 2 * DAY => Self::Yesterday,
            _ => Self::Days(elapsed / DAY),
        }
    }

    pub(crate) fn text(self, cx: &App) -> String {
        let counted = |key, count: u64| interpolate(tr(cx, key), &[("count", &count.to_string())]);
        match self {
            Self::Never => tr(cx, "library.never").to_owned(),
            Self::JustNow => tr(cx, "home.ago.now").to_owned(),
            Self::Minutes(count) => counted("home.ago.minutes", count),
            Self::Hours(count) => counted("home.ago.hours", count),
            Self::Yesterday => tr(cx, "library.yesterday").to_owned(),
            Self::Days(days) => interpolate(tr(cx, "library.days"), &[("days", &days.to_string())]),
        }
    }

    /// The same span as a large figure and the unit that follows it.
    pub(crate) fn figure(self, cx: &App) -> (String, &'static str) {
        match self {
            Self::Never => ("—".to_owned(), ""),
            Self::JustNow => ("0".to_owned(), tr(cx, "home.ago.unit.minutes")),
            Self::Minutes(count) => (count.to_string(), tr(cx, "home.ago.unit.minutes")),
            Self::Hours(count) => (count.to_string(), tr(cx, "home.ago.unit.hours")),
            Self::Yesterday => ("1".to_owned(), tr(cx, "home.ago.unit.days")),
            Self::Days(count) => (count.to_string(), tr(cx, "home.ago.unit.days")),
        }
    }
}

pub(crate) fn elapsed(last: Option<u64>, time: u64, cx: &App) -> String {
    Ago::since(last, time).text(cx)
}

pub(crate) fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

#[cfg(test)]
#[path = "../../../../tests/frontend/app/src/i18n/ago.rs"]
mod tests;
