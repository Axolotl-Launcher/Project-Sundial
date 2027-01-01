// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use axlauncher_ui::KeyDownEvent;

impl RecipeGenerator {
    pub(super) fn subscribe_all(&mut self, cx: &mut Context<'_, Self>) {
        let inputs = &self.inputs;
        for input in [
            &inputs.group,
            &inputs.name,
            &inputs.experience,
            &inputs.cooking_time,
            &inputs.result_count,
            &inputs.predicates[0],
            &inputs.predicates[1],
            &inputs.predicates[2],
        ] {
            cx.subscribe(input, Self::field_event).detach();
        }
        cx.subscribe(&inputs.search, |_, _, _: &InputEvent, cx| cx.notify())
            .detach();
        cx.subscribe(&self.version, Self::version_event).detach();
        cx.subscribe(&self.recipe_type, Self::type_event).detach();
        cx.subscribe(&self.category, Self::category_event).detach();
        cx.subscribe(&self.name_mode, Self::name_mode_event)
            .detach();
        cx.subscribe(&self.trim_pattern, Self::trim_event).detach();
        cx.subscribe(
            &self.potion_pickers[0],
            |this, _, event: &SelectEvent<_>, cx| {
                this.potion_event(0, event, cx);
            },
        )
        .detach();
        cx.subscribe(
            &self.potion_pickers[1],
            |this, _, event: &SelectEvent<_>, cx| {
                this.potion_event(1, event, cx);
            },
        )
        .detach();
        cx.subscribe(
            &self.potion_pickers[2],
            |this, _, event: &SelectEvent<_>, cx| {
                this.potion_event(2, event, cx);
            },
        )
        .detach();
    }

    fn field_event(
        &mut self,
        _: Entity<InputState>,
        event: &InputEvent,
        cx: &mut Context<'_, Self>,
    ) {
        if matches!(event, InputEvent::Change) && !self.syncing {
            self.apply_fields(cx);
        }
    }

    fn version_event(
        &mut self,
        _: Entity<SelectState<Vec<OptionLabel<JavaVersionId>>>>,
        _: &SelectEvent<Vec<OptionLabel<JavaVersionId>>>,
        cx: &mut Context<'_, Self>,
    ) {
        let Some(&version) = self.version.read(cx).selected_value() else {
            return;
        };
        if version.as_str() == self.project.selected_version {
            return;
        }
        switch_project_version(&mut self.project, version);
        self.load_resources(cx);
        self.pending_sync = true;
        self.schedule_save(cx);
        cx.notify();
    }

    fn type_event(
        &mut self,
        _: Entity<SelectState<Vec<OptionLabel<RecipeType>>>>,
        _: &SelectEvent<Vec<OptionLabel<RecipeType>>>,
        cx: &mut Context<'_, Self>,
    ) {
        let Some(&recipe_type) = self.recipe_type.read(cx).selected_value() else {
            return;
        };
        let Some(recipe) = self.recipe_mut() else {
            return;
        };
        if recipe.recipe_type == recipe_type {
            return;
        }
        recipe.recipe_type = recipe_type;
        recipe.slots.clear();
        recipe.category.clear();
        self.pending_sync = true;
        self.recipe_edited(cx);
    }

    fn category_event(
        &mut self,
        _: Entity<SelectState<Vec<OptionLabel<String>>>>,
        _: &SelectEvent<Vec<OptionLabel<String>>>,
        cx: &mut Context<'_, Self>,
    ) {
        let value = self
            .category
            .read(cx)
            .selected_value()
            .cloned()
            .unwrap_or_default();
        if let Some(recipe) = self.recipe_mut()
            && recipe.category != value
        {
            recipe.category = value;
            self.recipe_edited(cx);
        }
    }

    fn name_mode_event(
        &mut self,
        _: Entity<SelectState<Vec<OptionLabel<NameMode>>>>,
        _: &SelectEvent<Vec<OptionLabel<NameMode>>>,
        cx: &mut Context<'_, Self>,
    ) {
        let Some(&mode) = self.name_mode.read(cx).selected_value() else {
            return;
        };
        if let Some(recipe) = self.recipe_mut()
            && recipe.name_mode != mode
        {
            recipe.name_mode = mode;
            self.recipe_edited(cx);
        }
    }

    fn trim_event(
        &mut self,
        _: Entity<SelectState<Vec<OptionLabel<String>>>>,
        _: &SelectEvent<Vec<OptionLabel<String>>>,
        cx: &mut Context<'_, Self>,
    ) {
        let value = self
            .trim_pattern
            .read(cx)
            .selected_value()
            .cloned()
            .unwrap_or_default();
        if let Some(recipe) = self.recipe_mut()
            && recipe.smithing.trim_pattern != value
        {
            recipe.smithing.trim_pattern = value;
            self.recipe_edited(cx);
        }
    }

    fn potion_event(
        &mut self,
        index: usize,
        _: &SelectEvent<Vec<OptionLabel<String>>>,
        cx: &mut Context<'_, Self>,
    ) {
        let value = self.potion_pickers[index]
            .read(cx)
            .selected_value()
            .cloned()
            .unwrap_or_default();
        let Some(recipe) = self.recipe_mut() else {
            return;
        };
        let brewing = recipe.brewing.get_or_insert_with(BrewingState::default);
        let slot = match index {
            0 => &mut brewing.input_potion,
            1 => &mut brewing.reagent_potion,
            _ => &mut brewing.output_potion,
        };
        if *slot != value {
            *slot = value;
            self.recipe_edited(cx);
        }
    }

    fn apply_fields(&mut self, cx: &mut Context<'_, Self>) {
        let group = self.inputs.group.read(cx).value().to_string();
        let name = self.inputs.name.read(cx).value().to_string();
        let experience = self
            .inputs
            .experience
            .read(cx)
            .value()
            .trim()
            .parse::<f64>()
            .ok()
            .filter(|value| value.is_finite())
            .unwrap_or(0.)
            .max(0.);
        let cooking = self
            .inputs
            .cooking_time
            .read(cx)
            .value()
            .trim()
            .parse::<u32>()
            .ok();
        let count = self
            .inputs
            .result_count
            .read(cx)
            .value()
            .trim()
            .parse::<u32>()
            .ok();
        let predicates: [String; 3] =
            std::array::from_fn(|index| self.inputs.predicates[index].read(cx).value().to_string());
        let Some(recipe) = self.recipe_mut() else {
            return;
        };
        recipe.group = group;
        recipe.name = name;
        recipe.cooking.experience = experience;
        if recipe.cooking.time.is_some()
            && let Some(cooking) = cooking
        {
            recipe.cooking.time = Some(cooking.max(1));
        }
        if let Some(slot) = result_count_slot(recipe.recipe_type)
            && let Some(count) = count
            && let Some(value) = recipe.slots.get_mut(&slot)
        {
            value.set_count(count.clamp(1, result_count_max(recipe.recipe_type)));
        }
        let brewing = recipe.brewing.get_or_insert_with(BrewingState::default);
        brewing.input_predicate = predicates[0].clone();
        brewing.reagent_predicate = predicates[1].clone();
        brewing.output_components = predicates[2].clone();
        self.fields_edited(cx);
    }
}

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
