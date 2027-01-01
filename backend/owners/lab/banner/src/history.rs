// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use crate::design::BannerDesign;

pub const MAX_HISTORY: usize = 50;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DesignHistory {
    pub past: Vec<BannerDesign>,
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

    // no-trace: pure banner domain computation; no I/O or span context.
    pub fn record(&mut self, snapshot: BannerDesign) {
        self.past.push(snapshot);
        trim_oldest(&mut self.past);
        self.future.clear();
    }

    // no-trace: pure banner domain computation; no I/O or span context.
    pub fn undo(&mut self, current: BannerDesign) -> Option<BannerDesign> {
        let previous = self.past.pop()?;
        self.future.insert(0, current);
        self.future.truncate(MAX_HISTORY);
        Some(previous)
    }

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
