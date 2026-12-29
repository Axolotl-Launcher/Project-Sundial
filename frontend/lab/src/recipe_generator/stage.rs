// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! The recipe stage: painted layout, slot hit testing and drag interaction.

use super::RecipeGenerator;
use super::drag::DRAG_THRESHOLD;
use super::drag::{self, DragSource, DropEffect, HoverKind};
use axlauncher_recipe::{
    RECIPE_IMAGE_HEIGHT, RECIPE_IMAGE_WIDTH, RecipeSlot, RecipeState, SlotBox, SlotValue,
    get_recipe_layout, hit_slot, layout_target_slot,
};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    AnyElement, App, Bounds, Context, DispatchPhase, Entity, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, Pixels, Point, ScrollDelta, ScrollEvent, Window, canvas, div,
    point, px, rgb, rgba, size,
};

/// The side of the dragged ghost icon in logical pixels.
pub(super) const GHOST_SIDE: f32 = 40.;
/// The shortest side of a slot icon relative to its slot box.
pub(super) const ICON_SCALE: f32 = 0.9;

/// A press on a filled editable slot before the drag threshold is crossed.
pub(super) struct Press {
    pub(super) slot: RecipeSlot,
    pub(super) start: Point<Pixels>,
}

/// An in-flight drag carrying its source slot.
pub(super) struct ActiveDrag {
    pub(super) source: DragSource,
}

/// Retained stage interaction state.
#[derive(Default)]
pub(super) struct Stage {
    pub(super) bounds: Bounds<Pixels>,
    pub(super) press: Option<Press>,
    pub(super) drag: Option<ActiveDrag>,
    pub(super) pointer: Option<Point<Pixels>>,
}

impl Stage {
    /// Whether a press or drag is in progress.
    pub(super) fn is_active(&self) -> bool {
        self.press.is_some() || self.drag.is_some()
    }
}

impl RecipeGenerator {
    /// The stage canvas element with its pointer handlers.
    pub(super) fn stage_element(&self, cx: &Context<'_, Self>) -> AnyElement {
        let view = cx.entity();
        let resize = cx.listener(Self::stage_resize);
        let paint = cx.entity();
        let move_out = cx.listener(Self::stage_move);
        let up_out = cx.listener(Self::stage_up);
        let canvas = canvas(
            move |area: Bounds<Pixels>, window: &mut Window, cx: &mut App| {
                record_bounds(area, window, cx, &view, resize);
            },
            move |area: Bounds<Pixels>, (), window: &mut Window, cx: &mut App| {
                paint_canvas(area, window, cx, &paint, move_out, up_out);
            },
        )
        .size_full();

        div()
            .id("recipe-stage")
            .relative()
            .w_full()
            .aspect_ratio(RECIPE_IMAGE_WIDTH as f32 / RECIPE_IMAGE_HEIGHT as f32)
            .overflow_hidden()
            .rounded_lg()
            .cursor_pointer()
            .on_mouse_down(MouseButton::Left, cx.listener(Self::stage_down))
            .on_mouse_move(cx.listener(Self::stage_move))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::stage_up))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::stage_up))
            .on_scroll(cx.listener(Self::stage_scroll))
            .child(canvas)
            .children(self.stage_hint(cx))
            .into_any_element()
    }

    fn stage_hint(&self, cx: &Context<'_, Self>) -> Option<AnyElement> {
        let drag = self.stage.drag.as_ref()?;
        let recipe = self.recipe()?;
        let target = drag::hover_target(recipe, self.slot_under(self.stage.pointer));
        let kind = drag::hover_kind(recipe, &drag.source, target);
        let key = match kind {
            HoverKind::Move => "recipe-generator.drag.move",
            HoverKind::Swap => "recipe-generator.drag.swap",
            HoverKind::Copy => "recipe-generator.drag.copy",
            HoverKind::Delete => "recipe-generator.drag.delete",
            HoverKind::Blocked => "recipe-generator.drag.blocked",
        };
        Some(
            div()
                .absolute()
                .top(px(8.))
                .left(px(0.))
                .right(px(0.))
                .flex()
                .justify_center()
                .child(
                    div()
                        .px(px(10.))
                        .py(px(4.))
                        .rounded_md()
                        .bg(rgba(0x000000B8))
                        .text_xs()
                        .text_color(rgb(0xFFFFFF))
                        .child(super::tr(cx, key)),
                )
                .into_any_element(),
        )
    }

    fn stage_resize(&mut self, area: &Bounds<Pixels>, _: &mut Window, cx: &mut Context<'_, Self>) {
        self.stage.bounds = *area;
        cx.notify();
    }

    /// The layout slot under a window position, when the pointer is inside the stage.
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

    /// The slot a pointer position addresses, resolving trim layouts to their target.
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
        if !drag::is_editable(recipe, slot) || !recipe.slots.contains_key(&slot) {
            return;
        }
        self.stage.press = Some(Press {
            slot,
            start: event.position,
        });
        self.stage.pointer = Some(event.position);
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
        self.stage.drag = Some(ActiveDrag {
            source: DragSource::Slot(press.slot),
        });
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
        let effect = match self.stage.drag.take() {
            Some(active) => self.drop_effect(&active, event.position),
            // A click without movement clears the slot, as in the first-generation editor.
            None => DropEffect::Delete { from: press.slot },
        };
        self.stage.pointer = None;
        self.commit_effect(effect, cx);
    }

    fn drop_effect(&self, active: &ActiveDrag, position: Point<Pixels>) -> DropEffect {
        let Some(recipe) = self.recipe() else {
            return DropEffect::None;
        };
        let target = drag::hover_target(recipe, self.slot_under(Some(position)));
        drag::effect_for(recipe, &active.source, target)
    }

    fn stage_scroll(&mut self, event: &ScrollEvent, _: &mut Window, cx: &mut Context<'_, Self>) {
        let Some((slot, next)) = self.wheel_count(event) else {
            return;
        };
        self.set_slot_count(slot, next, cx);
        cx.stop_propagation();
    }

    /// The result count a wheel notch over a result slot requests.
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
            (current + 1).min(maximum)
        } else {
            current.saturating_sub(1).max(1)
        };
        (next != current).then_some((slot, next))
    }

    /// Applies a drag or click effect to the selected recipe.
    pub(super) fn commit_effect(&mut self, effect: DropEffect, cx: &mut Context<'_, Self>) {
        if effect == DropEffect::None {
            return;
        }
        let Some(recipe) = self.recipe_mut() else {
            return;
        };
        drag::apply_effect(recipe, &effect);
        self.recipe_edited(cx);
    }

    /// Sets the stack count of a slot that holds an item.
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

    /// Warms the GPU icon cache for every texture the stage shows.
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
            let DragSource::Slot(slot) = &drag.source;
            textures.extend(self.slot_texture(*slot));
        }
        for texture in textures {
            self.icons.icon(&texture);
        }
    }

    /// The texture key shown for a slot's current value, including potion variants.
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
            SlotValue::VanillaTag { id } => self.tag_texture(id),
            SlotValue::CustomTag { .. } => None,
        }
    }

    pub(super) fn barrier_texture(&self) -> Option<String> {
        self.context
            .item("minecraft:barrier")
            .and_then(|item| item.texture.clone())
    }
}

fn record_bounds(
    area: Bounds<Pixels>,
    window: &mut Window,
    cx: &mut App,
    view: &Entity<RecipeGenerator>,
    resize: impl Fn(&Bounds<Pixels>, &mut Window, &mut App) + 'static,
) {
    if view.read(cx).stage.bounds != area {
        window.defer(cx, move |window, cx| resize(&area, window, cx));
    }
}

fn paint_canvas<M, U>(
    area: Bounds<Pixels>,
    window: &mut Window,
    cx: &mut App,
    view: &Entity<RecipeGenerator>,
    move_out: M,
    up_out: U,
) where
    M: Fn(&MouseMoveEvent, &mut Window, &mut App) + 'static,
    U: Fn(&MouseUpEvent, &mut Window, &mut App) + 'static,
{
    let active = view.read(cx).stage.is_active();
    view.read(cx).paint_stage(area, window, cx);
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

pub(super) fn box_rect(area: Bounds<Pixels>, scale: f32, slot_box: SlotBox) -> Bounds<Pixels> {
    let origin = area.origin + point(px(slot_box.x1 * scale), px(slot_box.y1 * scale));
    Bounds::new(
        origin,
        size(px(slot_box.width() * scale), px(slot_box.height() * scale)),
    )
}
