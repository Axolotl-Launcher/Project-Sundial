// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::{
    Inspector, Orbit,
    projection::{Mode, Pins},
};
use crate::{i18n::tr, seed_map::camera::capture_motion};
use axlauncher_core::desktop::seed_map::{Feature, Layout};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, AnyElement, AppContext, Context, CursorStyle, Entity, IntoElement, Label,
    MouseButton, QuietTabs, Scrollbar, Slider, SliderEvent, SliderState, Window, div, h_flex, img,
    secondary_button, v_flex,
};

/// Match the renderer's frame while using the full width of the pane.
pub(super) const PREVIEW_ASPECT: f32 = 4. / 3.;

impl Inspector {
    /// Use the same pointer capture as the map when a drag leaves the preview.
    fn size_probe(&self, cx: &Context<'_, Self>) -> impl IntoElement + use<> {
        let preview = self.preview.clone();
        let drag = self.drag.map(|_| cx.listener(Self::rotate));
        axlauncher_ui::canvas(
            move |bounds, _, _| preview.set(bounds),
            move |bounds, (), window, _| {
                drag.into_iter()
                    .for_each(|listen| capture_motion(bounds, window, listen));
            },
        )
        .absolute()
        .size_full()
    }

    pub(super) fn modes(&self, cx: &Context<'_, Self>) -> AnyElement {
        let tabs = QuietTabs::segmented("structure-modes")
            .tab(None, "3D")
            .tab(None, tr(cx, "seed-map.plan"))
            .selected_index(usize::from(self.orbit.plan))
            .on_change(cx.listener(|this, index, _, cx| {
                this.orbit.plan = *index == 1;
                this.redraw(cx);
            }));
        let fit = secondary_button("structure-fit", false, cx)
            .label(tr(cx, "seed-map.preview.fit"))
            .on_click(cx.listener(|this, _, window, cx| {
                this.orbit = Orbit {
                    mode: this.orbit.mode,
                    pins: this.orbit.pins,
                    plan: this.orbit.plan,
                    ..Orbit::for_structure(this.marker.kind)
                };
                this.set_focus(None, window, cx);
            }));
        h_flex()
            .justify_between()
            .gap_2()
            .child(tabs)
            .child(fit)
            .into_any_element()
    }
    fn render_modes(&self, layout: &Layout, cx: &Context<'_, Self>) -> Option<AnyElement> {
        if layout.blocks.is_empty() {
            return None;
        }
        let mut tabs = QuietTabs::segmented("structure-render")
            .tab(None, tr(cx, "seed-map.preview.frames"))
            .tab(None, tr(cx, "seed-map.preview.blocks"));
        if matches!(
            self.marker.kind,
            Feature::TrialChambers | Feature::Monument | Feature::Mansion
        ) || layout
            .parts
            .first()
            .is_some_and(|p| p.name == "bastion/treasure/big_air_full")
        {
            tabs = tabs.tab(None, tr(cx, "seed-map.preview.cutaway"));
        }
        Some(
            tabs.selected_index(self.orbit.mode as usize)
                .on_change(cx.listener(|this, index, window, cx| {
                    this.orbit.mode = match index {
                        0 => Mode::Frames,
                        2 => Mode::Cutaway,
                        _ => Mode::Blocks,
                    };
                    this.reset_slice(window, cx);
                    this.redraw(cx);
                }))
                .into_any_element(),
        )
    }

    fn gravel_pins(&self, layout: &Layout, cx: &Context<'_, Self>) -> AnyElement {
        let layers = [Pins::Off, Pins::Containers, Pins::Rare];
        let index = layers
            .iter()
            .position(|&layer| self.orbit.pins == layer)
            .unwrap_or_default();
        let count = |key, n: usize| tr(cx, key).replace("{count}", &n.to_string());
        let visible = layout
            .insight
            .containers()
            .filter(|c| super::projection::visible(self.orbit, c.piece, c.y))
            .collect::<Vec<_>>();
        let rare = visible.iter().filter(|c| c.rare_archaeology()).count();
        QuietTabs::segmented("archaeology-pins")
            .tab(None, tr(cx, "seed-map.trail.off"))
            .tab(None, count("seed-map.trail.brushable", visible.len()))
            .tab(None, count("seed-map.trail.rare-only", rare))
            .selected_index(index)
            .on_change(
                cx.listener(move |this, next: &usize, _, cx| this.show_pins(layers[*next], cx)),
            )
            .into_any_element()
    }

    pub(super) fn preview_toggles(&self, layout: &Layout, cx: &Context<'_, Self>) -> AnyElement {
        let modes = self.render_modes(layout, cx);
        let containers = layout.insight.containers().len();
        let points = layout.insight.markers().len();
        let loot = match (self.marker.kind, containers) {
            (_, 0) => None,
            (Feature::TrailRuins, _) => Some(self.gravel_pins(layout, cx)),
            _ => Some(self.pin_toggle(Pins::Containers, containers, cx)),
        };
        h_flex()
            .gap_2()
            .flex_wrap()
            .children(modes)
            .children(loot)
            .when(points > 0, |row| {
                row.child(self.pin_toggle(Pins::Landmarks(0), points, cx))
            })
            .into_any_element()
    }

    pub(super) fn preview(&self, window: &mut Window, cx: &mut Context<'_, Self>) -> AnyElement {
        let frame = div()
            .id("structure-preview")
            .relative()
            .w_full()
            .aspect_ratio(PREVIEW_ASPECT)
            .flex_shrink_0()
            .rounded_lg()
            .bg(cx.theme().muted)
            .overflow_hidden()
            .cursor(if self.drag.is_some() {
                CursorStyle::ClosedHand
            } else {
                CursorStyle::OpenHand
            })
            .on_scroll(cx.listener(Self::zoom))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::start))
            .on_mouse_down(MouseButton::Right, cx.listener(Self::start))
            .on_mouse_move(cx.listener(Self::rotate))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::release))
            .on_mouse_up(MouseButton::Right, cx.listener(Self::release))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::release))
            .on_mouse_up_out(MouseButton::Right, cx.listener(Self::release))
            .child(self.size_probe(cx))
            .on_hover(cx.listener(|this, over: &bool, _, cx| this.leave_preview(*over, cx)))
            .when_some(self.frame.as_ref(), |view, frame| {
                view.child(img(frame.image.clone()).absolute().inset_0().size_full())
            })
            .children(self.world_axes(cx))
            .children(self.located_pin(window, cx))
            .children(self.hover_card(cx));
        h_flex()
            .w_full()
            .flex_shrink_0()
            .justify_center()
            .child(frame)
            .into_any_element()
    }

    fn leave_preview(&mut self, over: bool, cx: &mut Context<'_, Self>) {
        if !over && self.hover.take().is_some() {
            cx.notify();
        }
    }

    pub(super) fn slice_slider(
        layout: &Layout,
        cx: &mut Context<'_, Self>,
    ) -> Option<Entity<SliderState>> {
        let visible = layout.parts.iter().filter(|p| !p.is_guide());
        let low = visible.clone().map(|p| p.min[1]).min()?;
        let high = visible.map(|p| p.max[1]).max()?;
        let slider = cx.new(|_| {
            SliderState::new()
                .min(low as f32)
                .max(high as f32)
                .step(1.)
                .default_value(high as f32)
        });
        cx.subscribe(&slider, Self::slice_changed).detach();
        Some(slider)
    }

    fn slice_changed(
        &mut self,
        slider: Entity<SliderState>,
        event: &SliderEvent,
        cx: &mut Context<'_, Self>,
    ) {
        let SliderEvent::Change(value) = event else {
            return;
        };
        let y = value.end();
        let cut = (y < slider.read(cx).max_value()).then_some(y as i32);
        if self.orbit.cut != cut {
            self.orbit.cut = cut;
            self.redraw(cx);
        }
    }

    pub(super) fn slice_controls(&self, cx: &Context<'_, Self>) -> Option<AnyElement> {
        let slider = self.slice.as_ref()?;
        let state = slider.read(cx);
        let y = state.value().end() as i32;
        let scrolls_with_parts = self.compact && self.expanded_width.is_none();
        Some(
            h_flex()
                .w_full()
                .pr_2()
                .gap_3()
                .child(
                    Label::new(format!("Y ≤ {y}"))
                        .text_sm()
                        .w_16()
                        .flex_shrink_0(),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .when(scrolls_with_parts, |track| track.mr(Scrollbar::width()))
                        .child(
                            Slider::new(slider)
                                .disabled(state.min_value() == state.max_value())
                                .accessibility_label(tr(cx, "seed-map.preview.slice-height")),
                        ),
                )
                .into_any_element(),
        )
    }

    pub(super) fn layout_controls(
        &self,
        layout: &Layout,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let actions = self.actions(window, cx);
        if layout.parts.is_empty() {
            return actions;
        }
        v_flex()
            .w_full()
            .gap_2()
            .flex_shrink_0()
            .child(self.modes(cx))
            .child(self.preview(window, cx))
            .child(self.preview_toggles(layout, cx))
            .children(self.landmark_controls(layout, cx))
            .child(
                Label::new(tr(cx, "seed-map.preview.controls"))
                    .text_xs()
                    .text_color(cx.theme().muted_foreground),
            )
            .children(self.slice_controls(cx))
            .child(actions)
            .into_any_element()
    }
}
