// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

mod paint;

use super::RecipeGenerator;
use super::drag::DRAG_THRESHOLD;
use super::drag::{self, DragSource, DropEffect};
use axlauncher_recipe::{
    RECIPE_IMAGE_HEIGHT, RECIPE_IMAGE_WIDTH, RecipeSlot, RecipeState, SlotValue, get_recipe_layout,
    hit_slot, layout_target_slot,
};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    AnyElement, App, Bounds, Context, DispatchPhase, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, Pixels, Point, ScrollDelta, ScrollEvent, Window, canvas, div, px,
};

pub(super) const GHOST_SIDE: f32 = 40.;
pub(super) const ICON_SCALE: f32 = 0.9;

pub(super) enum PressSource {
    Slot(RecipeSlot),
    Palette(SlotValue),
}

pub(super) struct Press {
    pub(super) source: PressSource,
    pub(super) start: Point<Pixels>,
}

#[derive(Default)]
pub(super) struct Stage {
    pub(super) bounds: Bounds<Pixels>,
    pub(super) press: Option<Press>,
    pub(super) drag: Option<DragSource>,
    pub(super) pointer: Option<Point<Pixels>>,
    pub(super) selected: Option<RecipeSlot>,
    suppress_click: bool,
}

impl Stage {
    fn defer_resize(
        current: Bounds<Pixels>,
        area: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut App,
        resize: impl FnOnce(&Bounds<Pixels>, &mut Window, &mut App) + 'static,
    ) {
        if current != area {
            window.defer(cx, move |window, cx| resize(&area, window, cx));
        }
    }

    pub(super) fn is_active(&self) -> bool {
        self.press.is_some() || self.drag.is_some()
    }

    pub(super) fn begin_press(&mut self, source: PressSource, position: Point<Pixels>) {
        self.suppress_click = false;
        self.press = Some(Press {
            source,
            start: position,
        });
        self.pointer = Some(position);
    }

    pub(super) fn take_suppressed_click(&mut self) -> bool {
        let suppressed = self.suppress_click;
        self.suppress_click = false;
        suppressed
    }
}

impl RecipeGenerator {
    pub(super) fn stage_element(&self, cx: &Context<'_, Self>) -> AnyElement {
        div()
            .id("recipe-stage")
            .relative()
            .w_full()
            .aspect_ratio(RECIPE_IMAGE_WIDTH as f32 / RECIPE_IMAGE_HEIGHT as f32)
            .rounded_lg()
            .cursor_pointer()
            .on_mouse_down(MouseButton::Left, cx.listener(Self::stage_down))
            .on_mouse_move(cx.listener(Self::stage_move))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::stage_up))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::stage_up))
            .on_scroll(cx.listener(Self::stage_scroll))
            .child(Self::stage_canvas(cx))
            .children(self.stage_hint(cx))
            .into_any_element()
    }

    fn stage_resize(&mut self, area: &Bounds<Pixels>, _: &mut Window, cx: &mut Context<'_, Self>) {
        self.stage.bounds = *area;
        cx.notify();
    }

    pub(super) fn slot_under(&self, position: Option<Point<Pixels>>) -> Option<RecipeSlot> {
        let position = position?;
        let recipe = self.recipe()?;
        let bounds = self.stage.bounds;
        if bounds.size.width <= px(0.) || !bounds.contains(&position) {
            return None;
        }
        let scale = f32::from(bounds.size.width) / RECIPE_IMAGE_WIDTH as f32;
        let x = f32::from(position.x - bounds.origin.x) / scale;
        let y = f32::from(position.y - bounds.origin.y) / scale;
        hit_slot(recipe.recipe_type, x, y)
    }

    fn target_under(&self, position: Option<Point<Pixels>>) -> Option<RecipeSlot> {
        let recipe = self.recipe()?;
        self.slot_under(position)
            .map(|slot| layout_target_slot(recipe.recipe_type, slot))
    }

    fn stage_down(&mut self, event: &MouseDownEvent, _: &mut Window, cx: &mut Context<'_, Self>) {
        let Some(slot) = self.target_under(Some(event.position)) else {
            return;
        };
        let Some(recipe) = self.recipe() else {
            return;
        };
        if drag::is_disabled(recipe, slot) {
            return;
        }
        self.stage
            .begin_press(PressSource::Slot(slot), event.position);
        cx.notify();
    }

    fn stage_move(&mut self, event: &MouseMoveEvent, _: &mut Window, cx: &mut Context<'_, Self>) {
        if self.stage.press.is_none() {
            return;
        }
        self.stage.pointer = Some(event.position);
        if self.stage.drag.is_none() && self.moved_past_threshold(event.position) {
            self.begin_drag();
        }
        cx.notify();
    }

    fn begin_drag(&mut self) {
        let Some(press) = self.stage.press.as_ref() else {
            return;
        };
        self.stage.drag = self.drag_source_for(&press.source);
    }

    fn drag_source_for(&self, source: &PressSource) -> Option<DragSource> {
        match source {
            PressSource::Slot(slot) => {
                let recipe = self.recipe()?;
                drag::can_start_drag(recipe, *slot).then_some(DragSource::Slot(*slot))
            }
            PressSource::Palette(value) => Some(DragSource::Palette(value.clone())),
        }
    }

    fn moved_past_threshold(&self, position: Point<Pixels>) -> bool {
        let Some(press) = self.stage.press.as_ref() else {
            return false;
        };
        let dx = f32::from(position.x - press.start.x);
        let dy = f32::from(position.y - press.start.y);
        (dx * dx + dy * dy).sqrt() >= DRAG_THRESHOLD
    }

    fn stage_up(&mut self, event: &MouseUpEvent, _: &mut Window, cx: &mut Context<'_, Self>) {
        let Some(press) = self.stage.press.take() else {
            return;
        };
        self.stage.pointer = None;
        let Some(active) = self.stage.drag.take() else {
            self.click_press(press.source, cx);
            return;
        };
        if matches!(active, DragSource::Palette(_)) {
            self.stage.suppress_click = true;
        }
        let effect = self.drop_effect(&active, event.position);
        self.commit_effect(effect, cx);
    }

    fn click_press(&mut self, source: PressSource, cx: &mut Context<'_, Self>) {
        let PressSource::Slot(slot) = source else {
            return;
        };
        let Some(recipe) = self.recipe() else {
            return;
        };
        if drag::is_editable(recipe, slot) && recipe.slots.contains_key(&slot) {
            self.commit_effect(DropEffect::Delete { from: slot }, cx);
            return;
        }
        self.stage.selected = (self.stage.selected != Some(slot)).then_some(slot);
        cx.notify();
    }

    fn drop_effect(&self, active: &DragSource, position: Point<Pixels>) -> DropEffect {
        let Some(recipe) = self.recipe() else {
            return DropEffect::None;
        };
        let target = self.drag_target(recipe, Some(position));
        drag::effect_for(recipe, active, target)
    }

    fn stage_scroll(&mut self, event: &ScrollEvent, _: &mut Window, cx: &mut Context<'_, Self>) {
        let Some((slot, next)) = self.wheel_count(event) else {
            return;
        };
        self.set_slot_count(slot, next, cx);
        cx.stop_propagation();
    }

    fn wheel_count(&self, event: &ScrollEvent) -> Option<(RecipeSlot, u32)> {
        let slot = self.target_under(Some(event.position))?;
        let recipe = self.recipe()?;
        if super::result_count_slot(recipe.recipe_type) != Some(slot) {
            return None;
        }
        let current = recipe.slots.get(&slot)?.count().unwrap_or(1);
        let maximum = super::result_count_max(recipe.recipe_type);
        let up = match event.delta {
            ScrollDelta::Lines(lines) => lines.y < 0.,
            ScrollDelta::Pixels(delta) => delta.y > px(0.),
        };
        let next = if up {
            current.saturating_add(1)
        } else {
            current.saturating_sub(1)
        }
        .clamp(1, maximum);
        (next != current).then_some((slot, next))
    }

    pub(super) fn commit_effect(&mut self, effect: DropEffect, cx: &mut Context<'_, Self>) {
        if effect == DropEffect::None {
            return;
        }
        if let Some(recipe) = self.recipe_mut() {
            drag::apply_effect(recipe, &effect);
        }
        self.stage.selected = None;
        self.recipe_edited(cx);
    }

    pub(super) fn set_slot_count(
        &mut self,
        slot: RecipeSlot,
        count: u32,
        cx: &mut Context<'_, Self>,
    ) {
        if let Some(recipe) = self.recipe_mut()
            && let Some(value) = recipe.slots.get_mut(&slot)
        {
            value.set_count(count);
        }
        self.recipe_edited(cx);
    }

    pub(super) fn warm_icons(&mut self) {
        self.icons.ensure_backgrounds();
        let Some(recipe) = self.recipe() else {
            return;
        };
        let layout = get_recipe_layout(recipe.recipe_type);
        let mut textures: Vec<String> = layout
            .slots
            .iter()
            .filter_map(|(layout_slot, _)| {
                let slot = layout_target_slot(recipe.recipe_type, *layout_slot);
                self.slot_texture(slot)
            })
            .collect();
        if let Some(barrier) = self.barrier_texture() {
            textures.push(barrier);
        }
        if let Some(drag) = &self.stage.drag {
            match drag {
                DragSource::Slot(slot) => textures.extend(self.slot_texture(*slot)),
                DragSource::Palette(value) => textures.extend(self.value_texture(value)),
            }
        }
        for texture in textures {
            self.icons.icon(&texture);
        }
    }

    pub(super) fn selected_slot(&self) -> Option<RecipeSlot> {
        let recipe = self.recipe()?;
        let slot = self.stage.selected?;
        let in_layout = get_recipe_layout(recipe.recipe_type)
            .slots
            .iter()
            .any(|(layout_slot, _)| layout_target_slot(recipe.recipe_type, *layout_slot) == slot);
        (in_layout && !drag::is_disabled(recipe, slot)).then_some(slot)
    }

    pub(super) fn slot_texture(&self, slot: RecipeSlot) -> Option<String> {
        let recipe = self.recipe()?;
        let value = recipe.slots.get(&slot)?;
        if let SlotValue::Item { id, .. } = value
            && let Some(potion) = self.slot_potion(recipe, slot)
            && let Some(texture) = self.potion_texture(id, &potion)
        {
            return Some(texture);
        }
        self.value_texture(value)
    }

    fn potion_texture(&self, id: &str, potion: &str) -> Option<String> {
        self.potion_items
            .iter()
            .find(|item| item.id == id && item.potion == potion)
            .and_then(|item| item.texture.clone())
    }

    fn slot_potion(&self, recipe: &RecipeState, slot: RecipeSlot) -> Option<String> {
        let brewing = recipe.brewing.as_ref()?;
        let potion = match slot {
            RecipeSlot::BrewingInput => &brewing.input_potion,
            RecipeSlot::BrewingReagent => &brewing.reagent_potion,
            RecipeSlot::BrewingResult => &brewing.output_potion,
            _ => return None,
        };
        (!potion.is_empty()).then(|| potion.clone())
    }

    fn value_texture(&self, value: &SlotValue) -> Option<String> {
        match value {
            SlotValue::Item { id, .. } => {
                self.context.item(id).and_then(|item| item.texture.clone())
            }
            SlotValue::CustomItem { .. } => None,
            SlotValue::VanillaTag { id, .. } => self.tag_texture(id),
            SlotValue::CustomTag { .. } => None,
        }
    }

    pub(super) fn barrier_texture(&self) -> Option<String> {
        self.context
            .item("minecraft:barrier")
            .and_then(|item| item.texture.clone())
    }

    fn stage_canvas(cx: &Context<'_, Self>) -> impl IntoElement + use<> {
        let view = cx.entity();
        let resize = cx.listener(Self::stage_resize);
        let paint = cx.entity();
        let move_out = cx.listener(Self::stage_move);
        let up_out = cx.listener(Self::stage_up);
        canvas(
            move |area: Bounds<Pixels>, window: &mut Window, cx: &mut App| {
                Stage::defer_resize(view.read(cx).stage.bounds, area, window, cx, resize);
            },
            move |area: Bounds<Pixels>, (), window: &mut Window, cx: &mut App| {
                let page = paint.read(cx);
                page.paint_stage(area, window, cx);
                track_drag_outside(area, window, page.stage.is_active(), move_out, up_out);
            },
        )
        .size_full()
    }
}

fn track_drag_outside<M, U>(
    area: Bounds<Pixels>,
    window: &mut Window,
    active: bool,
    move_out: M,
    up_out: U,
) where
    M: Fn(&MouseMoveEvent, &mut Window, &mut App) + 'static,
    U: Fn(&MouseUpEvent, &mut Window, &mut App) + 'static,
{
    if !active {
        return;
    }
    window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
        if phase == DispatchPhase::Capture && !area.contains(&event.position) {
            move_out(event, window, cx);
        }
    });
    window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
        if phase == DispatchPhase::Capture && !area.contains(&event.position) {
            up_out(event, window, cx);
        }
    });
}
