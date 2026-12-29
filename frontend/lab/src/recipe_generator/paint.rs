// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Stage painting: background, slot icons, hover highlight and drag ghost.

use super::RecipeGenerator;
use super::drag::{self, DragSource, DropTarget, HoverKind};
use super::stage::{ActiveDrag, GHOST_SIDE, ICON_SCALE, box_rect};
use axlauncher_recipe::{
    RECIPE_IMAGE_WIDTH, RecipeSlot, RecipeState, RecipeType, SlotBox, get_recipe_layout,
    layout_target_slot,
};
use axlauncher_ui::{App, Bounds, Corners, Pixels, Point, Window, fill, px, rgb, rgba, size};

const HIGHLIGHT_PRIMARY: u32 = 0x38BDF8;
const HIGHLIGHT_SWAP: u32 = 0xF59E0B;
const HIGHLIGHT_BLOCKED: u32 = 0xEF4444;
const SWAP_OVERLAY: u32 = 0x38BDF826;

fn highlight_color(kind: HoverKind) -> u32 {
    match kind {
        HoverKind::Move | HoverKind::Copy => HIGHLIGHT_PRIMARY,
        HoverKind::Swap => HIGHLIGHT_SWAP,
        HoverKind::Delete | HoverKind::Blocked => HIGHLIGHT_BLOCKED,
    }
}

fn highlighted_slot(
    active: &ActiveDrag,
    kind: HoverKind,
    target: DropTarget,
) -> Option<RecipeSlot> {
    if kind == HoverKind::Delete {
        let DragSource::Slot(slot) = &active.source;
        return Some(*slot);
    }
    match target {
        DropTarget::Slot(slot) | DropTarget::Result(slot) => Some(slot),
        DropTarget::Delete | DropTarget::Invalid => None,
    }
}

pub(super) fn slot_rect(
    recipe_type: RecipeType,
    area: Bounds<Pixels>,
    scale: f32,
    target: RecipeSlot,
) -> Option<Bounds<Pixels>> {
    let layout = get_recipe_layout(recipe_type);
    layout
        .slots
        .iter()
        .find(|(layout_slot, _)| layout_target_slot(recipe_type, *layout_slot) == target)
        .map(|(_, slot_box)| box_rect(area, scale, *slot_box))
}

impl RecipeGenerator {
    pub(super) fn paint_stage(&self, area: Bounds<Pixels>, window: &mut Window, cx: &App) {
        let Some(recipe) = self.recipe() else {
            return;
        };
        let scale = f32::from(area.size.width) / RECIPE_IMAGE_WIDTH as f32;
        if let Some(image) = self.icons.background(recipe.recipe_type) {
            let _ = window.paint_image(area, area, Corners::default(), image, 0, false);
        }
        let layout = get_recipe_layout(recipe.recipe_type);
        for (layout_slot, slot_box) in layout.slots {
            self.paint_slot(recipe, *layout_slot, *slot_box, area, scale, window);
        }
        self.paint_drag(recipe, area, scale, window, cx);
    }

    fn paint_slot(
        &self,
        recipe: &RecipeState,
        layout_slot: RecipeSlot,
        slot_box: SlotBox,
        area: Bounds<Pixels>,
        scale: f32,
        window: &mut Window,
    ) {
        let rect = box_rect(area, scale, slot_box);
        let target = layout_target_slot(recipe.recipe_type, layout_slot);
        if drag::is_disabled(recipe, target) {
            self.paint_disabled_slot(window, rect);
            return;
        }
        if let Some(texture) = self.slot_texture(target) {
            self.paint_icon(window, rect, &texture);
        }
    }

    fn paint_disabled_slot(&self, window: &mut Window, rect: Bounds<Pixels>) {
        window.paint_quad(fill(rect, rgba(0x00000094)));
        if let Some(texture) = self.barrier_texture() {
            self.paint_icon(window, rect, &texture);
        }
    }

    fn paint_icon(&self, window: &mut Window, rect: Bounds<Pixels>, texture: &str) {
        let Some(image) = self.icons.cached(texture) else {
            return;
        };
        let side = f32::from(rect.size.width).min(f32::from(rect.size.height)) * ICON_SCALE;
        let icon = Bounds::centered_at(rect.center(), size(px(side), px(side)));
        let _ = window.paint_image(icon, icon, Corners::default(), image, 0, false);
    }

    fn paint_drag(
        &self,
        recipe: &RecipeState,
        area: Bounds<Pixels>,
        scale: f32,
        window: &mut Window,
        _: &App,
    ) {
        let Some(active) = self.stage.drag.as_ref() else {
            return;
        };
        let target = drag::hover_target(recipe, self.slot_under(self.stage.pointer));
        let kind = drag::hover_kind(recipe, &active.source, target);
        let color = highlight_color(kind);
        if let Some(slot) = highlighted_slot(active, kind, target) {
            self.paint_highlight(recipe.recipe_type, area, scale, window, slot, kind);
        }
        let Some(pointer) = self.stage.pointer else {
            return;
        };
        if !area.contains(&pointer) {
            return;
        }
        let DragSource::Slot(slot) = &active.source;
        self.paint_ghost(window, pointer, self.slot_texture(*slot), color);
    }

    fn paint_highlight(
        &self,
        recipe_type: RecipeType,
        area: Bounds<Pixels>,
        scale: f32,
        window: &mut Window,
        slot: RecipeSlot,
        kind: HoverKind,
    ) {
        let Some(rect) = slot_rect(recipe_type, area, scale, slot) else {
            return;
        };
        let overlay = if kind == HoverKind::Swap {
            SWAP_OVERLAY
        } else {
            0x00000000
        };
        window.paint_quad(
            fill(rect, rgba(overlay))
                .border_widths(px(2.))
                .border_color(rgb(highlight_color(kind))),
        );
    }

    fn paint_ghost(
        &self,
        window: &mut Window,
        pointer: Point<Pixels>,
        texture: Option<String>,
        color: u32,
    ) {
        let ghost = Bounds::centered_at(pointer, size(px(GHOST_SIDE), px(GHOST_SIDE)));
        window.paint_quad(
            fill(ghost, rgba(0x1E293BCC))
                .border_widths(px(1.))
                .border_color(rgb(color)),
        );
        if let Some(texture) = texture
            && let Some(image) = self.icons.cached(&texture)
        {
            let inner = ghost.inset(px(3.));
            let _ = window.paint_image(inner, inner, Corners::default(), image, 0, false);
        }
    }
}
