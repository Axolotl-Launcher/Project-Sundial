// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! The selected instance stays aligned with its icon as the library scrolls.

use std::{cell::Cell, path::PathBuf, rc::Rc, time::Duration};

use axlauncher_core::desktop::instance_model::Instance;
use axlauncher_ui::kit::base::{ElementExt as _, Presence, Spring, Transition, spring};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, Context, Div, ElementId, FontWeight, Pixels, ScrollDelta, ScrollEvent, Window,
    div, px,
};

use super::{Geometry, RootView, TITLE_GUTTER, TITLE_WIDTH_EM};

const TAIL_GROUP: &str = "home-title-tail";

#[derive(Default)]
pub(super) struct Titles {
    open: bool,
    height: Rc<Cell<Pixels>>,
    pixels: f32,
    destination: f32,
    previous: Option<PathBuf>,
}

pub(super) struct Frame {
    pub(super) reveal: f32,
    pub(super) previous: Option<(PathBuf, f32)>,
    offset: f32,
}

impl Titles {
    fn step(&mut self, delta: ScrollDelta) -> i32 {
        match delta {
            ScrollDelta::Lines(lines) => i32::from(lines.y < 0.) - i32::from(lines.y > 0.),
            ScrollDelta::Pixels(delta) => self.pixel_step(-f32::from(delta.y)),
        }
    }

    fn pixel_step(&mut self, distance: f32) -> i32 {
        if self.pixels * distance < 0. {
            self.pixels = 0.;
        }
        self.pixels += distance;
        if self.pixels.abs() < 48. {
            return 0;
        }
        let step = self.pixels.signum() as i32;
        self.pixels %= 48.;
        step
    }
}

impl RootView {
    pub(super) fn close_titles(&mut self, cx: &mut Context<'_, Self>) {
        let titles = &mut self.home.titles;
        if titles.open {
            titles.open = false;
            titles.pixels = 0.;
            cx.notify();
        }
    }

    fn hover_titles(&mut self, over: &bool, _: &mut Window, cx: &mut Context<'_, Self>) {
        if !over {
            self.close_titles(cx);
        }
    }

    pub(super) fn open_titles(&mut self, cx: &mut Context<'_, Self>) {
        if !self.home.titles.open && self.instances.entries().nth(1).is_some() {
            self.home.titles.open = true;
            cx.notify();
        }
    }

    fn wheel_titles(&mut self, event: &ScrollEvent, cx: &mut Context<'_, Self>) {
        if !self.home.titles.open {
            return;
        }
        cx.stop_propagation();
        let step = self.home.titles.step(event.delta);
        if step == 0 {
            return;
        }
        let entries = self.instances.entries().collect::<Vec<_>>();
        let Some(index) = entries
            .iter()
            .position(|entry| self.instances.is_selected(entry.location().directory()))
        else {
            return;
        };
        let Some(next) = index
            .checked_add_signed(step as isize)
            .and_then(|i| entries.get(i))
        else {
            return;
        };
        self.choose_title(next.location().directory().to_owned(), step, cx);
    }

    fn choose_title(&mut self, path: PathBuf, steps: i32, cx: &mut Context<'_, Self>) {
        if !self.home.titles.open || self.instances.is_selected(&path) {
            return;
        }
        let Some(current) = self.instances.selected() else {
            return;
        };
        let previous = current.location().directory().to_owned();
        let ready = self.instance_art_ready(current);
        self.select_instance(path.clone(), cx);
        if !self.instances.is_selected(&path) {
            return;
        }
        let titles = &mut self.home.titles;
        titles.destination += steps as f32;
        if ready || titles.previous.is_none() {
            titles.previous = Some(previous);
        }
        if titles.previous.as_ref() == Some(&path) {
            titles.previous = None;
        }
    }

    pub(super) fn title_frame(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> Frame {
        let ready = self.home.titles.previous.is_some()
            && self
                .instances
                .selected()
                .is_some_and(|entry| self.instance_art_ready(entry));
        let titles = &mut self.home.titles;
        titles.open &= self.instances.entries().nth(1).is_some();
        let reveal = spring(
            "home-title-reveal",
            f32::from(titles.open),
            Spring::new(Duration::from_millis(320)),
            window,
            cx,
        );
        let position = spring(
            "home-title-position",
            titles.destination,
            Spring::new(Duration::from_millis(300)),
            window,
            cx,
        );
        let previous = titles.previous.as_ref().and_then(|path| {
            let progress = Presence::new(
                ElementId::Name(format!("home-art:{}", path.display()).into()),
                ready,
            )
            .transition(Transition::new(Duration::from_millis(120)))
            .sample(window, cx)
            .progress;
            (progress < 1. && !cx.reduce_motion()).then(|| (path.clone(), 1. - progress))
        });
        if previous.is_none() {
            titles.previous = None;
        }
        Frame {
            reveal,
            previous,
            offset: titles.destination - position,
        }
    }
}

impl RootView {
    pub(super) fn title_column(
        &self,
        geometry: Geometry,
        frame: &Frame,
        cx: &Context<'_, Self>,
    ) -> impl IntoElement + use<> {
        let size = geometry.name;
        let height = (size * 1.2).max(px(44.));
        let pitch = size * 1.56;
        let mut column = div()
            .id("home-title-column")
            .debug_selector(|| "home-title-column".into())
            .absolute()
            .left(px(82.) - TITLE_GUTTER)
            .ml_5()
            .right_0()
            .max_w(size * TITLE_WIDTH_EM + TITLE_GUTTER)
            .overflow_hidden()
            .on_hover(cx.listener(Self::hover_titles))
            .on_scroll(cx.listener(|view, event, _, cx| view.wheel_titles(event, cx)));
        if frame.reveal <= 0. && !self.home.titles.open {
            return column.top_0().h(height);
        }
        let entries = self.instances.entries().collect::<Vec<_>>();
        let Some(index) = entries
            .iter()
            .position(|entry| self.instances.is_selected(entry.location().directory()))
        else {
            return column.top_0().h(height);
        };
        let position = index as f32 - frame.offset;
        let above = pitch.min(geometry.heading_top());
        let measured = self.home.titles.height.clone();
        let viewport = TitleViewport::new(measured.get(), height, pitch);
        let visible = viewport.visible_end(position, entries.len());
        let open = self.home.titles.open;
        if open {
            let end = visible.clamp(index + 2, index + 5).min(entries.len());
            self.preload_nearby_art(&entries[..end], index);
        }
        let first = (position.floor() as usize).saturating_sub(1);
        column = column
            .top(-above)
            .bottom_0()
            .on_prepaint(move |bounds, window, _| {
                let available = bounds.size.height - above;
                measure(&measured, available, window);
            });
        let approach = above + (pitch * viewport.clear_until()).max(height);
        let rows = entries
            .into_iter()
            .enumerate()
            .take(visible + 1)
            .skip(first);
        let choices = rows.map(|(slot, entry)| {
            let distance = slot as f32 - position;
            let (top, depth) = viewport.row(distance, above, pitch, approach);
            let step = slot as i32 - index as i32;
            let selected = open && step == 0;
            let row = frame.row(entry.name(), size, distance, (top, depth), selected, cx);
            let choice = Self::title_choice(row, entry, step, open, cx);
            (depth > 0., choice)
        });
        place_titles(column, approach, choices)
    }

    fn title_choice(
        row: Div,
        entry: &Instance,
        step: i32,
        open: bool,
        cx: &Context<'_, Self>,
    ) -> axlauncher_ui::AnyElement {
        if step == 0 || !open {
            return row.into_any_element();
        }
        let path = entry.location().directory().to_owned();
        let id = ElementId::Name(format!("home-title:{}", path.display()).into());
        row.id(id)
            .debug_selector(move || format!("home-title-row-{step}"))
            .hover(|style| style.opacity(1.))
            .active(|style| style.opacity(0.72))
            .on_click(cx.listener(move |view, _, _, cx| view.choose_title(path.clone(), step, cx)))
            .into_any_element()
    }
}

fn place_titles(
    mut column: axlauncher_ui::Stateful<Div>,
    approach: Pixels,
    choices: impl Iterator<Item = (bool, axlauncher_ui::AnyElement)>,
) -> axlauncher_ui::Stateful<Div> {
    // Clear both soft labels as the pointer reaches the row above them, including the gaps.
    let mut tail_area = div()
        .group(TAIL_GROUP)
        .debug_selector(|| TAIL_GROUP.into())
        .absolute()
        .left_0()
        .right_0()
        .top(approach)
        .bottom_0();
    for (soft, choice) in choices {
        if soft {
            tail_area = tail_area.child(choice);
        } else {
            column = column.child(choice);
        }
    }
    column.child(tail_area)
}

impl Frame {
    fn row(
        &self,
        name: &str,
        size: Pixels,
        distance: f32,
        (y, depth): (Pixels, f32),
        keep_sharp: bool,
        cx: &axlauncher_ui::App,
    ) -> Div {
        let focus = (1. - distance.abs()).max(0.);
        let blur = if keep_sharp || cx.reduce_motion() {
            0.
        } else {
            (0.42 * (1. - self.reveal)).max(depth)
        };
        let label = title_text(name, size * (0.76 + 0.24 * focus), blur, depth > 0.);
        div()
            .absolute()
            .left(TITLE_GUTTER)
            .right_0()
            .top(y)
            .h((size * 1.2).max(px(44.)))
            .flex()
            .items_center()
            .cursor_pointer()
            .text_color(cx.theme().foreground)
            .child(label)
            .opacity(self.reveal * (0.57 + 0.43 * focus))
    }
}

fn measure(measured: &Cell<Pixels>, available: Pixels, window: &Window) {
    if (measured.replace(available) - available).abs() > px(1.) {
        window.request_animation_frame();
    }
}

/// The blur stays anchored to the viewport, even when the library ends above it.
struct TitleViewport {
    bottom: f32,
}

impl TitleViewport {
    fn new(available: Pixels, height: Pixels, pitch: Pixels) -> Self {
        Self {
            bottom: ((available - height * 0.5) / pitch).max(0.),
        }
    }

    fn visible_end(&self, position: f32, count: usize) -> usize {
        let last = (position + self.bottom).floor() as usize;
        (last + 1).min(count)
    }

    fn clear_until(&self) -> f32 {
        (self.bottom.floor() - 2.).max(0.)
    }

    fn blur_at(&self, row: f32) -> f32 {
        0.08 * (row - self.clear_until()).clamp(0., 2.)
    }

    fn row(&self, distance: f32, above: Pixels, pitch: Pixels, approach: Pixels) -> (Pixels, f32) {
        let y = above + above * distance.min(0.) + pitch * distance.max(0.);
        let depth = self.blur_at(distance);
        let top = if depth > 0. { y - approach } else { y };
        (top, depth)
    }
}

/// Approximate defocus by sampling a disc, with denser coverage at its centre.
fn title_text(name: &str, size: Pixels, blur: f32, soft: bool) -> Div {
    let name = axlauncher_ui::SharedString::from(name.to_owned());
    let label = || {
        div()
            .w_full()
            .truncate()
            .text_size(size)
            .line_height(size * 1.2)
            .font_weight(FontWeight::EXTRA_BOLD)
            .child(name.clone())
    };
    let radius = size * blur;
    if radius < px(0.5) {
        return label().debug_selector(move || format!("home-title-sharp-{name}"));
    }
    let mut samples = div()
        .absolute()
        .inset_0()
        .when(soft, |v| v.group_hover(TAIL_GROUP, |s| s.invisible()));
    const SAMPLES: usize = 24;
    for i in 0..SAMPLES {
        let angle = i as f32 * 2.399_963_1;
        let r = radius * ((i as f32 + 0.5) / SAMPLES as f32).powf(0.72);
        samples = samples.child(
            label()
                .absolute()
                .left(r * angle.cos())
                .top(r * angle.sin())
                .opacity(1.25 / SAMPLES as f32),
        );
    }
    div()
        .relative()
        .w_full()
        .h(size * 1.2)
        .child(samples)
        .when(soft, |v| {
            v.child(label().invisible().group_hover(TAIL_GROUP, |s| s.visible()))
        })
}

#[cfg(all(test, debug_assertions))]
#[path = "../../../../../tests/frontend/app/src/panel/home/titles.rs"]
mod tests;
