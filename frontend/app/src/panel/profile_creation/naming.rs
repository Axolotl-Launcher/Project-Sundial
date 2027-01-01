// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_ui::{App, Context, Entity, InputEvent, InputState, Window};

use super::choices::kind_label;
use super::{ProfileCreation, nonempty};

impl ProfileCreation {
    pub(super) fn name_changed(
        &mut self,
        _: Entity<InputState>,
        event: &InputEvent,
        cx: &mut Context<'_, Self>,
    ) {
        if matches!(event, InputEvent::Change) && !self.writing_name {
            self.name_edited = true;
        }
        cx.notify();
    }

    pub(in crate::panel) fn configure_names(
        &mut self,
        names: Vec<String>,
        cx: &mut Context<'_, Self>,
    ) {
        self.taken_names = names;
        cx.notify();
    }

    pub(super) fn refresh_auto_name(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if self.name_edited {
            return;
        }
        let Some(name) = self.auto_name(cx) else {
            return;
        };
        if self.name.read(cx).value().as_ref() == name {
            return;
        }
        self.writing_name = true;
        self.name
            .update(cx, |input, cx| input.set_value(name, window, cx));
        self.writing_name = false;
    }

    fn auto_name(&self, cx: &App) -> Option<String> {
        let game = self.minecraft_value(cx)?;
        let game = nonempty(&game)?.to_owned();
        let base = match self.loader_kind(cx) {
            Some(kind) => format!("{game} {}", kind_label(kind)),
            None => game,
        };
        Some(self.unique_name(base))
    }

    pub(in crate::panel) fn release_name(&mut self, name: &str, cx: &mut Context<'_, Self>) {
        if let Some(index) = self.pending_names.iter().position(|held| held == name) {
            self.pending_names.remove(index);
            cx.notify();
        }
    }

    fn unique_name(&self, base: String) -> String {
        let taken =
            |name: &String| self.taken_names.contains(name) || self.pending_names.contains(name);
        let mut candidate = base.clone();
        let mut index = 2;
        while taken(&candidate) {
            candidate = format!("{base} {index}");
            index += 1;
        }
        candidate
    }
}
