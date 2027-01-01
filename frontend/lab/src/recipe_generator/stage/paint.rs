// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::super::drag::{self, DragSource, DropTarget, HoverKind};
use super::RecipeGenerator;
use super::{GHOST_SIDE, ICON_SCALE};
use axlauncher_recipe::{
    RECIPE_IMAGE_WIDTH, RecipeSlot, RecipeState, RecipeType, SlotBox, get_recipe_layout,
    layout_target_slot,
};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, AnyElement, App, Bounds, Context, Corners, FontWeight, Hsla, Pixels, Point,
    SurfaceLevels, Window, div, fill, point, px, rgba, size,
};

impl RecipeGenerator {
    fn highlighted_slot(
        active: &DragSource,
        kind: HoverKind,
        target: DropTarget,
    ) -> Option<RecipeSlot> {
        if kind == HoverKind::Delete {
            return match active {
                DragSource::Slot(slot) => Some(*slot),
                DragSource::Palette(_) => None,
            };
        }
        match target {
            DropTarget::Slot(slot) | DropTarget::Result(slot) => Some(slot),
            DropTarget::Delete | DropTarget::Invalid | DropTarget::Void => None,
        }
    }

    fn box_rect(area: Bounds<Pixels>, scale: f32, slot_box: SlotBox) -> Bounds<Pixels> {
        let origin = area.origin + point(px(slot_box.x1 * scale), px(slot_box.y1 * scale));
        Bounds::new(
            origin,
            size(px(slot_box.width() * scale), px(slot_box.height() * scale)),
        )
    }

    fn slot_rect(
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
            .map(|(_, slot_box)| Self::box_rect(area, scale, *slot_box))
    }

    pub(super) fn paint_stage(&self, area: Bounds<Pixels>, window: &mut Window, cx: &App) {
        let Some(recipe) = self.recipe() else {
            return;
        };
        let scale = f32::from(area.size.width) / RECIPE_IMAGE_WIDTH as f32;
        if let Some(image) = self.icons.background(recipe.recipe_type)
            && let Err(error) = window.paint_image(area, area, Corners::default(), image, 0, false)
        {
            tracing::warn!(%error, "Could not paint the recipe stage background");
        }
        let layout = get_recipe_layout(recipe.recipe_type);
        for (layout_slot, slot_box) in layout.slots {
            self.paint_slot(recipe, *layout_slot, *slot_box, area, scale, window);
        }
        self.paint_selection(recipe.recipe_type, area, scale, window, cx);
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
        let rect = Self::box_rect(area, scale, slot_box);
        let target = layout_target_slot(recipe.recipe_type, layout_slot);
        if drag::is_disabled(recipe, target) {
            self.paint_disabled_slot(window, rect);
            return;
        }
        if let Some(texture) = self.slot_texture(target) {
            self.paint_icon(window, rect, &texture);
        }
    }

    fn paint_selection(
        &self,
        recipe_type: RecipeType,
        area: Bounds<Pixels>,
        scale: f32,
        window: &mut Window,
        cx: &App,
    ) {
        let Some(slot) = self.selected_slot() else {
            return;
        };
        let Some(rect) = Self::slot_rect(recipe_type, area, scale, slot) else {
            return;
        };
        let color = cx.theme().primary;
        window.paint_quad(
            fill(rect, color.opacity(0.12))
                .corner_radii(px(4.))
                .border_widths(px(2.))
                .border_color(color),
        );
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
        if let Err(error) = window.paint_image(icon, icon, Corners::default(), image, 0, false) {
            tracing::warn!(%error, "Could not paint a recipe slot icon");
        }
    }

    fn paint_drag(
        &self,
        recipe: &RecipeState,
        area: Bounds<Pixels>,
        scale: f32,
        window: &mut Window,
        cx: &App,
    ) {
        let Some(active) = self.stage.drag.as_ref() else {
            return;
        };
        let target = self.drag_target(recipe, self.stage.pointer);
        let kind = drag::hover_kind(recipe, active, target);
        let accent = Self::accent_color(kind, cx);
        if let Some(slot) = Self::highlighted_slot(active, kind, target)
            && let Some(rect) = Self::slot_rect(recipe.recipe_type, area, scale, slot)
        {
            self.paint_highlight(window, rect, kind, cx);
        }
        let Some(pointer) = self.stage.pointer else {
            return;
        };
        if !area.contains(&pointer) {
            return;
        }
        let texture = match active {
            DragSource::Slot(slot) => self.slot_texture(*slot),
            DragSource::Palette(value) => self.value_texture(value),
        };
        self.paint_ghost(window, pointer, texture, accent, cx);
    }

    fn paint_highlight(
        &self,
        window: &mut Window,
        rect: Bounds<Pixels>,
        kind: HoverKind,
        cx: &App,
    ) {
        let color = Self::accent_color(kind, cx);
        let opacity = if kind == HoverKind::Swap { 0.26 } else { 0.16 };
        window.paint_quad(
            fill(rect, color.opacity(opacity))
                .corner_radii(px(4.))
                .border_widths(px(2.))
                .border_color(color),
        );
    }

    fn paint_ghost(
        &self,
        window: &mut Window,
        pointer: Point<Pixels>,
        texture: Option<String>,
        accent: Hsla,
        cx: &App,
    ) {
        let surfaces = SurfaceLevels::current(cx);
        let ghost = Bounds::centered_at(pointer, size(px(GHOST_SIDE), px(GHOST_SIDE)));
        window.paint_quad(
            fill(ghost, surfaces.overlay.opacity(0.94))
                .corner_radii(px(6.))
                .border_widths(px(1.))
                .border_color(accent),
        );
        let Some(texture) = texture else {
            return;
        };
        let Some(image) = self.icons.cached(&texture) else {
            return;
        };
        let inner = ghost.inset(px(4.));
        if let Err(error) = window.paint_image(inner, inner, Corners::default(), image, 0, false) {
            tracing::warn!(%error, "Could not paint the recipe drag ghost");
        }
    }

    pub(super) fn stage_hint(&self, cx: &Context<'_, Self>) -> Option<AnyElement> {
        if let Some(drag) = self.stage.drag.as_ref() {
            return self.drag_hint(drag, cx);
        }
        self.selected_slot()
            .map(|_| self.hint_chip("recipe-generator.slot-hint", HoverKind::Copy, cx))
    }

    fn drag_hint(&self, drag: &DragSource, cx: &Context<'_, Self>) -> Option<AnyElement> {
        let recipe = self.recipe()?;
        let target = self.drag_target(recipe, self.stage.pointer);
        if !Self::shows_hint(drag, target) {
            return None;
        }
        let kind = drag::hover_kind(recipe, drag, target);
        Some(self.hint_chip(Self::hint_key(drag, kind), kind, cx))
    }

    fn hint_chip(&self, key: &'static str, kind: HoverKind, cx: &Context<'_, Self>) -> AnyElement {
        let surfaces = SurfaceLevels::current(cx);
        let tone = if matches!(kind, HoverKind::Delete | HoverKind::Blocked) {
            cx.theme().danger
        } else {
            cx.theme().muted_foreground
        };
        div()
            .absolute()
            .top(px(8.))
            .left(px(0.))
            .right(px(0.))
            .flex()
            .justify_center()
            .child(
                div()
                    .px(px(9.))
                    .py(px(5.))
                    .text_xs()
                    .font_weight(FontWeight::BOLD)
                    .rounded_md()
                    .border_1()
                    .border_color(surfaces.border)
                    .bg(surfaces.raised)
                    .shadow(surfaces.float_shadow(cx))
                    .text_color(tone)
                    .child(super::super::tr(cx, key)),
            )
            .into_any_element()
    }

    pub(super) fn pointer_in_stage(&self, position: Option<Point<Pixels>>) -> bool {
        position.is_some_and(|position| {
            self.stage.bounds.size.width > px(0.) && self.stage.bounds.contains(&position)
        })
    }

    pub(super) fn drag_target(
        &self,
        recipe: &RecipeState,
        position: Option<Point<Pixels>>,
    ) -> drag::DropTarget {
        drag::hover_target(
            recipe,
            self.pointer_in_stage(position),
            self.slot_under(position),
        )
    }

    fn hint_key(source: &DragSource, kind: HoverKind) -> &'static str {
        match (source, kind) {
            (DragSource::Palette(_), HoverKind::Copy) => "recipe-generator.drag.place",
            (_, HoverKind::Move) => "recipe-generator.drag.move",
            (_, HoverKind::Swap) => "recipe-generator.drag.swap",
            (_, HoverKind::Copy) => "recipe-generator.drag.copy",
            (_, HoverKind::Delete) => "recipe-generator.drag.delete",
            _ => "recipe-generator.drag.blocked",
        }
    }

    fn shows_hint(source: &DragSource, target: drag::DropTarget) -> bool {
        match source {
            DragSource::Palette(_) => {
                !matches!(target, drag::DropTarget::Delete | drag::DropTarget::Void)
            }
            DragSource::Slot(from) => {
                target != drag::DropTarget::Void && target != drag::DropTarget::Slot(*from)
            }
        }
    }

    fn accent_color(kind: HoverKind, cx: &App) -> Hsla {
        if matches!(kind, HoverKind::Delete | HoverKind::Blocked) {
            cx.theme().danger
        } else {
            cx.theme().primary
        }
    }
}
