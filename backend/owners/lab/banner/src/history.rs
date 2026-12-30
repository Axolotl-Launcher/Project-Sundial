// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Bounded undo and redo stacks for banner designs.

use crate::design::BannerDesign;

/// How many steps back the editor can go. Older snapshots are dropped.
pub const MAX_HISTORY: usize = 50;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DesignHistory {
    /// States that came before the current one, oldest first.
    pub past: Vec<BannerDesign>,
    /// States that were undone, next one to restore first.
    pub future: Vec<BannerDesign>,
}

impl DesignHistory {
    // no-trace: pure banner domain computation; no I/O or span context.
    pub fn can_undo(&self) -> bool {
        !self.past.is_empty()
    }

    // no-trace: pure banner domain computation; no I/O or span context.
    pub fn can_redo(&self) -> bool {
        !self.future.is_empty()
    }

    /// Records `snapshot` as the state to return to; a new edit drops the redo stack.
    // no-trace: pure banner domain computation; no I/O or span context.
    pub fn record(&mut self, snapshot: BannerDesign) {
        self.past.push(snapshot);
        trim_oldest(&mut self.past);
        self.future.clear();
    }

    /// Steps back one state, pushing `current` onto the redo stack.
    // no-trace: pure banner domain computation; no I/O or span context.
    pub fn undo(&mut self, current: BannerDesign) -> Option<BannerDesign> {
        let previous = self.past.pop()?;
        self.future.insert(0, current);
        self.future.truncate(MAX_HISTORY);
        Some(previous)
    }

    /// Steps forward one state, pushing `current` back onto the undo stack.
    // no-trace: pure banner domain computation; no I/O or span context.
    pub fn redo(&mut self, current: BannerDesign) -> Option<BannerDesign> {
        if self.future.is_empty() {
            return None;
        }
        let next = self.future.remove(0);
        self.past.push(current);
        trim_oldest(&mut self.past);
        Some(next)
    }
}

fn trim_oldest(stack: &mut Vec<BannerDesign>) {
    if stack.len() > MAX_HISTORY {
        let excess = stack.len() - MAX_HISTORY;
        stack.drain(..excess);
    }
}

#[cfg(test)]
#[path = "../../../../../tests/backend/owners/lab/banner/src/history.rs"]
mod tests;
