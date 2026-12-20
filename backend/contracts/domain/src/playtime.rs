// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Session intervals are stored in Unix seconds, independent of the viewer's time zone.
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, VecDeque};

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default)]
#[non_exhaustive]
pub struct Playtime {
    pub total_seconds: u64,
    pub session_count: u64,
    pub last_played_at: Option<String>,
    /// Recent (start, duration) pairs. Lifetime totals include older sessions too.
    #[serde(skip_serializing_if = "VecDeque::is_empty")]
    pub sessions: VecDeque<(u64, u64)>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub server_visits: BTreeMap<String, u64>,
}

/// Read-only session data with the persisted timestamp parsed for the desktop.
#[derive(Clone, Copy)]
pub struct History<'a> {
    pub total_seconds: u64,
    pub session_count: u64,
    pub last_played_at: Option<u64>,
    pub sessions: &'a VecDeque<(u64, u64)>,
    pub server_visits: &'a BTreeMap<String, u64>,
}

impl<'a> From<&'a Playtime> for History<'a> {
    fn from(time: &'a Playtime) -> Self {
        Self {
            total_seconds: time.total_seconds,
            session_count: time.session_count,
            last_played_at: time.last_played_at.as_deref().and_then(|s| s.parse().ok()),
            sessions: &time.sessions,
            server_visits: &time.server_visits,
        }
    }
}

impl Playtime {
    pub fn record(&mut self, end: u64, seconds: u64, server: Option<&str>) {
        let start = end.saturating_sub(seconds);
        self.total_seconds = self.total_seconds.saturating_add(seconds);
        self.session_count = self.session_count.saturating_add(1);
        self.last_played_at = Some(start.to_string());
        self.remember_session(start, seconds);
        if let Some(address) = server {
            self.server_visits
                .insert(address.to_ascii_lowercase(), start);
        }
    }

    fn remember_session(&mut self, start: u64, seconds: u64) {
        self.sessions.push_back((start, seconds));
        // Bound marker growth even for instances started repeatedly by automation.
        while self.sessions.len() > 4096 {
            self.sessions.pop_front();
        }
    }
}
