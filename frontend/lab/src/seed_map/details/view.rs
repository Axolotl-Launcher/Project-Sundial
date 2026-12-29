// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::{
    Inspector, Orbit,
    projection::{Mode, PinHit, Pins, Target},
};
use crate::i18n::tr;
use axlauncher_core::desktop::seed_map::{Feature, Layout};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, AnyElement, AppContext, Context, CursorStyle, Entity, IntoElement, Label,
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, QuietTabs, ScrollEvent, Slider,
    SliderEvent, SliderState, Window, div, h_flex, img, secondary_button, v_flex,
};

/// The preview texture width, independent of the displayed size.
const PREVIEW_PIXELS: f32 = super::projection::WIDTH as f32;
/// Match the renderer's frame while using the full width of the pane.
pub(super) const PREVIEW_ASPECT: f32 = 4. / 3.;
/// Pointer travel below this many pixels counts as a click rather than a drag.
const CLICK_SLOP: f32 = 4.;

impl Inspector {
    fn start(&mut self, event: &MouseDownEvent, _: &mut Window, _: &mut Context<'_, Self>) {
        let mut orbit = self.orbit;
        if event.button == MouseButton::Left
            && !orbit.plan
            && !self.rendering
            && let Some(frame) = &self.frame
        {
            orbit.pan = frame.rotation_pan;
        }
        self.drag = Some((event.position, orbit, event.button));
    }

    /// Primary drag orbits (or pans the plan view); secondary drag pans.
    fn rotate(&mut self, event: &MouseMoveEvent, _: &mut Window, cx: &mut Context<'_, Self>) {
        let Some((start, orbit, button)) = self.drag else {
            self.hover_pin(self.pin_hit(event.position), cx);
            return;
        };
        if event.pressed_button != Some(button) {
            self.drag = None;
            return;
        }
        let delta = event.position - start;
        let (dx, dy) = (f32::from(delta.x), f32::from(delta.y));
        if button == MouseButton::Right || self.orbit.plan {
            self.pan_from(orbit, [dx, dy]);
        } else {
            // As in OrbitControls, a drag spanning the viewport height turns
            // the model once. Derive every pose from the mouse-down snapshot.
            let height = f32::from(self.preview.get().size.height).max(1.);
            let radians = std::f32::consts::TAU / height;
            self.orbit.pan = orbit.pan;
            self.orbit.yaw = orbit.yaw - dx * radians;
            self.orbit.pitch = (orbit.pitch + dy * radians).clamp(-1.56, 1.56);
        }
        self.redraw(cx);
    }

    /// Only a click without a drag should pick a pin.
    fn release(&mut self, event: &MouseUpEvent, window: &mut Window, cx: &mut Context<'_, Self>) {
        let Some((start, _, _)) = self.drag.take() else {
            return;
        };
        let moved = event.position - start;
        if f32::from(moved.x).hypot(f32::from(moved.y)) > CLICK_SLOP {
            return;
        }
        match self.pin_hit(event.position).map(|hit| hit.target) {
            Some(Target::Container(id)) => self.open_container(id, window, cx),
            Some(Target::Landmark(id)) => self.show_pins(Pins::Landmarks(id), cx),
            None => {}
        }
    }

    fn pin_hit(&self, position: axlauncher_ui::Point<axlauncher_ui::Pixels>) -> Option<PinHit> {
        let bounds = self.preview.get();
        let ratio = PREVIEW_PIXELS / f32::from(bounds.size.width).max(1.);
        let local = position - bounds.origin;
        let at = [f32::from(local.x) * ratio, f32::from(local.y) * ratio];
        super::projection::pin_at(&self.frame.as_ref()?.hits, at)
    }

    fn pan_from(&mut self, orbit: Orbit, [dx, dy]: [f32; 2]) {
        let ratio = PREVIEW_PIXELS / f32::from(self.preview.get().size.width).max(1.);
        let Some(layout) = &self.layout else {
            return;
        };
        self.orbit.pan = super::projection::panned(layout, orbit, [dx * ratio, dy * ratio]);
    }

    /// Records the preview's on-screen width so drags pan by the pointer distance.
    fn size_probe(&self) -> impl IntoElement + use<> {
        let preview = self.preview.clone();
        axlauncher_ui::canvas(move |bounds, _, _| preview.set(bounds), |_, (), _, _| {})
            .absolute()
            .size_full()
    }

    fn zoom(&mut self, event: &ScrollEvent, window: &mut Window, cx: &mut Context<'_, Self>) {
        let delta = event.delta.pixel_delta(window.rem_size()).y / window.rem_size();
        let zoom = (self.orbit.zoom * 1.12_f32.powf(delta)).clamp(0.2, 40.);
        // Keep the world point beneath the wheel cursor fixed. The next
        // rotation still uses the point at the centre of the resulting view.
        let offset = event.position - self.preview.get().center();
        let shift = self.orbit.zoom / zoom - 1.;
        self.pan_from(
            self.orbit,
            [f32::from(offset.x) * shift, f32::from(offset.y) * shift],
        );
        self.orbit.zoom = zoom;
        self.redraw(cx);
        cx.stop_propagation();
    }
    fn modes(&self, cx: &Context<'_, Self>) -> AnyElement {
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

    fn preview_toggles(&self, layout: &Layout, cx: &Context<'_, Self>) -> AnyElement {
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

    fn preview(&self, window: &mut Window, cx: &mut Context<'_, Self>) -> AnyElement {
        let frame = div()
            .id("structure-preview")
            .relative()
            .w_full()
            .aspect_ratio(PREVIEW_ASPECT)
            .flex_shrink_0()
            .rounded_lg()
            .bg(cx.theme().muted)
            .overflow_hidden()
            .cursor(CursorStyle::OpenHand)
            .on_scroll(cx.listener(Self::zoom))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::start))
            .on_mouse_down(MouseButton::Right, cx.listener(Self::start))
            .on_mouse_move(cx.listener(Self::rotate))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::release))
            .on_mouse_up(
                MouseButton::Right,
                cx.listener(|this, _, _, _| this.drag = None),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _, _, _| this.drag = None),
            )
            .on_mouse_up_out(
                MouseButton::Right,
                cx.listener(|this, _, _, _| this.drag = None),
            )
            .child(self.size_probe())
            .on_hover(cx.listener(|this, over: &bool, _, cx| this.leave_preview(*over, cx)))
            .when_some(self.frame.as_ref(), |view, frame| {
                view.child(img(frame.image.clone()).absolute().inset_0().size_full())
            })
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

    pub(super) fn reset_slice(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.orbit.cut = None;
        let Some(slider) = &self.slice else {
            return;
        };
        slider.update(cx, |state, cx| {
            state.set_value(state.max_value(), window, cx)
        });
    }

    fn slice_controls(&self, cx: &Context<'_, Self>) -> Option<AnyElement> {
        let slider = self.slice.as_ref()?;
        let state = slider.read(cx);
        let y = state.value().end() as i32;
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
                    div().flex_1().min_w_0().child(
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
