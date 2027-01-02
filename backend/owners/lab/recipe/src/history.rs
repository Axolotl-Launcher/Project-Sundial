// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use crate::model::RecipeProject;

pub const MAX_HISTORY: usize = 50;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ProjectHistory {
    past: Vec<RecipeProject>,
    future: Vec<RecipeProject>,
}

impl ProjectHistory {
    // no-trace: pure recipe project history stack; no I/O or span context.
    pub fn can_undo(&self) -> bool {
        !self.past.is_empty()
    }

    // no-trace: pure recipe project history stack; no I/O or span context.
    pub fn can_redo(&self) -> bool {
        !self.future.is_empty()
    }

    // no-trace: pure recipe project history stack; no I/O or span context.
    pub fn record(&mut self, previous: RecipeProject) {
        if self.past.last() == Some(&previous) {
            return;
        }
        self.past.push(previous);
        trim_oldest(&mut self.past);
        self.future.clear();
    }

    // no-trace: pure recipe project history stack; no I/O or span context.
    pub fn undo(&mut self, current: RecipeProject) -> Option<RecipeProject> {
        let previous = self.past.pop()?;
        self.future.insert(0, current);
        self.future.truncate(MAX_HISTORY);
        Some(previous)
    }

    // no-trace: pure recipe project history stack; no I/O or span context.
    pub fn redo(&mut self, current: RecipeProject) -> Option<RecipeProject> {
        if self.future.is_empty() {
            return None;
        }
        let next = self.future.remove(0);
        self.past.push(current);
        trim_oldest(&mut self.past);
        Some(next)
    }
}

fn trim_oldest(stack: &mut Vec<RecipeProject>) {
    if stack.len() > MAX_HISTORY {
        let excess = stack.len() - MAX_HISTORY;
        stack.drain(..excess);
    }
}

#[cfg(test)]
#[path = "../../../../../tests/backend/owners/lab/recipe/src/history.rs"]
mod tests;
