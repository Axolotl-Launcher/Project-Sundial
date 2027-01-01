// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use axlauncher_ui::KeyDownEvent;

#[derive(Clone, Copy, PartialEq, Eq)]
enum EditKind {
    Step,
    Field,
}

impl RecipeGenerator {
    fn record_step(&mut self, kind: EditKind) {
        let opens_step = matches!(kind, EditKind::Field) && self.field_edit_open;
        if !opens_step {
            self.history.record(self.committed.clone());
        }
        self.field_edit_open = matches!(kind, EditKind::Field);
        self.committed = self.project.clone();
    }

    fn commit_edit(&mut self, kind: EditKind, cx: &mut Context<'_, Self>) {
        if self.project != self.committed {
            self.record_step(kind);
        }
        if kind == EditKind::Step {
            self.pending_sync = true;
        }
        self.schedule_save(cx);
        cx.notify();
    }

    pub(super) fn recipe_edited(&mut self, cx: &mut Context<'_, Self>) {
        self.commit_edit(EditKind::Step, cx);
    }

    pub(super) fn fields_edited(&mut self, cx: &mut Context<'_, Self>) {
        self.commit_edit(EditKind::Field, cx);
    }

    pub(super) fn undo(&mut self, cx: &mut Context<'_, Self>) {
        let Some(previous) = self.history.undo(self.project.clone()) else {
            return;
        };
        self.restore_project(previous, cx);
    }

    pub(super) fn redo(&mut self, cx: &mut Context<'_, Self>) {
        let Some(next) = self.history.redo(self.project.clone()) else {
            return;
        };
        self.restore_project(next, cx);
    }

    pub(super) fn key_down(
        &mut self,
        event: &KeyDownEvent,
        _: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if !matches!(self.persistence, Persistence::Ready) {
            return;
        }
        let modifiers = &event.keystroke.modifiers;
        if (!modifiers.control && !modifiers.platform) || modifiers.alt {
            return;
        }
        match event.keystroke.key.as_str() {
            "z" if modifiers.shift => self.redo(cx),
            "z" => self.undo(cx),
            "y" => self.redo(cx),
            _ => return,
        }
        cx.stop_propagation();
    }

    fn restore_project(&mut self, mut project: RecipeProject, cx: &mut Context<'_, Self>) {
        let selected = self.project.selected_recipe_id.clone();
        if project.recipes.iter().any(|recipe| recipe.id == selected) {
            project.selected_recipe_id = selected;
        }
        self.project = project;
        self.committed = self.project.clone();
        self.field_edit_open = false;
        self.stage = Stage::default();
        self.editing_item = None;
        self.editing_tag = None;
        self.rebuild_context();
        self.pending_sync = true;
        if self
            .resources
            .as_ref()
            .is_none_or(|resources| resources.version != self.selected_version())
        {
            self.load_resources(cx);
        }
        self.schedule_save(cx);
        cx.notify();
    }

    pub(super) fn reset_history(&mut self) {
        self.history = ProjectHistory::default();
        self.committed = self.project.clone();
        self.field_edit_open = false;
    }

    pub(super) fn keep_selection_in_history(&mut self) {
        self.committed
            .selected_recipe_id
            .clone_from(&self.project.selected_recipe_id);
        self.field_edit_open = false;
    }
}
