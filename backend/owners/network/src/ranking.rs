// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Stable source ordering with bounded exploration per route and object class.
use crate::health::Book;
use axlauncher_network_spi::{DownloadCandidate as Candidate, Gate, Role, Tier};
use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};
use std::time::Duration;
use tokio::time::Instant;
use url::{Origin, Url};

/// Interval for exploring download mirrors.
const EXPLORE_INTERVAL: std::time::Duration = Duration::from_secs(30);

#[derive(Debug, Default)]
pub(super) struct Ranking(Mutex<HashMap<(Origin, bool), Leader>>);
#[derive(Debug)]
struct Leader {
    origin: Origin,
    explored: Instant,
}
struct Ranked {
    candidate: Candidate,
    cost: f64,
    origin: Origin,
}
impl Ranking {
    pub(super) fn order(
        &self,
        book: &Book,
        items: Vec<Candidate>,
        size: Option<u64>,
        prefer: bool,
        explore: bool,
    ) -> Vec<Candidate> {
        let mut ranked = score(book, items, size, prefer);
        let Some(first) = ranked.first() else {
            return Vec::new();
        };
        let key = (first.origin.clone(), size.is_some_and(|s| s <= 1 << 20));
        ranked.sort_by(|a, b| {
            priority(a)
                .cmp(&priority(b))
                .then(a.cost.total_cmp(&b.cost))
        });
        if matches!(ranked[0].candidate.gate, Gate::Open(_)) {
            let probe = &mut ranked[0].candidate;
            book.probe_earliest(&probe.url);
            probe.gate = Gate::Probe;
        }
        if ranked.len() > 1 && ranked[0].candidate.gate == Gate::Ready {
            self.stabilize(key, &mut ranked, explore);
        }
        ranked.into_iter().map(|r| r.candidate).collect()
    }
    fn stabilize(&self, key: (Origin, bool), items: &mut [Ranked], explore: bool) {
        let now = Instant::now();
        let mut leaders = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let leader = leaders.entry(key).or_insert_with(|| Leader {
            origin: items[0].origin.clone(),
            explored: now,
        });
        if let Some(index) = items
            .iter()
            .position(|r| r.origin == leader.origin && priority(r) == priority(&items[0]))
            && items[0].cost > items[index].cost * 0.8
        {
            items.swap(0, index);
        }
        leader.origin = items[0].origin.clone();
        if explore
            && now.duration_since(leader.explored) >= EXPLORE_INTERVAL
            && let Some(i) = items
                .iter()
                .position(|r| r.origin != leader.origin && priority(r) == priority(&items[0]))
        {
            items.swap(0, i);
            leader.explored = now;
        }
    }
}
fn priority(r: &Ranked) -> (u8, Duration, Tier) {
    let (gate, until) = match r.candidate.gate {
        Gate::Probe => (0, Duration::ZERO),
        Gate::Ready => (1, Duration::ZERO),
        Gate::Open(delay) => (2, delay),
    };
    (gate, until, r.candidate.tier)
}
fn score(book: &Book, items: Vec<Candidate>, size: Option<u64>, prefer: bool) -> Vec<Ranked> {
    let mut ranked = Vec::with_capacity(items.len());
    let mut promote = false;
    for mut candidate in items {
        let health = book.snapshot(&candidate.url);
        candidate.gate = health.gate;
        if candidate.role == Role::Original && health.gate != Gate::Ready {
            promote = true;
        }
        let cost = health.cost(size)
            * if prefer && candidate.role == Role::Mirror {
                0.5
            } else {
                1.0
            };
        let origin =
            Url::parse(&candidate.url).map_or_else(|_| Origin::new_opaque(), |url| url.origin());
        ranked.push(Ranked {
            candidate,
            cost,
            origin,
        });
    }
    if promote {
        for entry in &mut ranked {
            entry.candidate.tier = Tier::Primary;
        }
    }
    ranked
}
