// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! The selected instance stays aligned with its icon as the library scrolls.

use std::{cell::Cell, path::PathBuf, rc::Rc, time::Duration};

use axlauncher_core::desktop::instance_model::Instance;
use axlauncher_ui::kit::base::{Spring, spring};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, Context, Div, ElementId, FontWeight, Pixels, ScrollDelta, ScrollEvent, Window,
    div, px,
};

use super::{Geometry, RootView, TITLE_GUTTER, TITLE_WIDTH_EM};

/// Spring duration for revealing panel titles.
const TITLE_REVEAL_SPRING: std::time::Duration = Duration::from_millis(320);
/// Spring duration for moving panel titles.
const TITLE_POSITION_SPRING: std::time::Duration = Duration::from_millis(300);

const TAIL_GROUP: &str = "home-title-tail";
const MAX_BELOW: f32 = 5.;

#[derive(Default)]
pub(super) struct Titles {
    pub(super) open: bool,
    pub(super) confirmed: bool,
    pub(super) height: Rc<Cell<Pixels>>,
    pub(super) start_name: String,
    pixels: f32,
    destination: f32,
    pub(super) previous: Option<PathBuf>,
}

pub(super) struct Frame {
    pub(super) reveal: f32,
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

    pub(super) fn choose_title(&mut self, path: PathBuf, steps: i32, cx: &mut Context<'_, Self>) {
        let previous = self
            .instances
            .selected()
            .filter(|entry| self.home.titles.previous.is_none() || self.instance_art_ready(entry))
            .map(|entry| entry.location().directory().to_owned());
        self.select_instance(path.clone(), cx);
        if !self.instances.is_selected(&path) {
            return;
        }
        let titles = &mut self.home.titles;
        titles.destination += steps as f32;
        titles.previous = previous
            .or_else(|| titles.previous.take())
            .filter(|old| old != &path);
    }

    pub(super) fn title_frame(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> Frame {
        let titles = &mut self.home.titles;
        titles.open &= self.instances.entries().nth(1).is_some();
        let reveal = spring(
            "home-title-reveal",
            f32::from(titles.open),
            Spring::new(TITLE_REVEAL_SPRING),
            window,
            cx,
        );
        let position = spring(
            "home-title-position",
            titles.destination,
            Spring::new(TITLE_POSITION_SPRING),
            window,
            cx,
        );
        Frame {
            reveal,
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
        let mut column = Self::title_area(size, cx);
        if frame.reveal <= 0. && !self.home.titles.open {
            return column.top_0().size_0();
        }
        let entries = self.instances.entries().collect::<Vec<_>>();
        let Some(index) = entries
            .iter()
            .position(|entry| self.instances.is_selected(entry.location().directory()))
        else {
            return column.top_0().h(height);
        };
        let position = index as f32 - frame.offset;
        let above = if position > 0. {
            pitch.min(geometry.heading_top())
        } else {
            px(0.)
        };
        let measured = self.home.titles.height.get();
        let available = measured.clamp(height, height + pitch * MAX_BELOW);
        let viewport = TitleViewport::new(available, height, pitch);
        let visible = viewport.visible_end(position, entries.len());
        let open = self.home.titles.open;
        if open {
            let end = visible.clamp(index + 2, index + 5).min(entries.len());
            self.preload_nearby_art(&entries[..end], index);
        }
        let first = (position.floor() as usize).saturating_sub(1).min(visible);
        let below = pitch * (entries.len() as f32 - 1. - position).max(0.);
        column = column
            .top(-above)
            .h(above + available.min(height + below))
            .pl(TITLE_GUTTER)
            .font_weight(FontWeight::EXTRA_BOLD)
            .child(title_sizer(&self.home.titles.start_name, size))
            .children(
                entries[first..visible]
                    .iter()
                    .map(|entry| title_sizer(entry.name(), size * 0.76)),
            );
        let approach = above + (pitch * viewport.clear_until()).max(height);
        let rows = entries
            .into_iter()
            .enumerate()
            .take(visible)
            .skip(first)
            .filter(|(slot, _)| open || *slot != index);
        let choices = rows.map(|(slot, entry)| {
            let distance = slot as f32 - position;
            let (top, depth) = viewport.row(distance, above, pitch, approach);
            let step = slot as i32 - index as i32;
            let selected = step == 0;
            let row = frame.row(entry.name(), size, distance, (top, depth), selected, cx);
            let choice = Self::title_choice(row, entry, step, open, cx);
            (depth > 0., choice)
        });
        place_titles(column, approach, choices)
    }

    fn title_area(size: Pixels, cx: &Context<'_, Self>) -> axlauncher_ui::Stateful<Div> {
        div()
            .id("home-title-column")
            .debug_selector(|| "home-title-column".into())
            .absolute()
            .left(px(82.) - TITLE_GUTTER)
            .ml_5()
            .max_w(size * TITLE_WIDTH_EM + TITLE_GUTTER)
            .overflow_hidden()
            .on_hover(cx.listener(Self::hover_titles))
            .on_scroll(cx.listener(|view, event, _, cx| view.wheel_titles(event, cx)))
    }

    fn title_choice(
        row: Div,
        entry: &Instance,
        step: i32,
        open: bool,
        cx: &Context<'_, Self>,
    ) -> axlauncher_ui::AnyElement {
        if !open {
            return row.into_any_element();
        }
        let path = entry.location().directory().to_owned();
        let id = ElementId::Name(format!("home-title:{}", path.display()).into());
        row.id(id)
            .debug_selector(move || format!("home-title-row-{step}"))
            .hover(|style| style.opacity(1.))
            .active(|style| style.opacity(0.72))
            .on_click(cx.listener(move |view, _, _, cx| {
                view.choose_title(path.clone(), step, cx);
                view.home.titles.confirmed = step == 0;
                view.close_titles(cx);
            }))
            .into_any_element()
    }
}

fn title_sizer(name: &str, size: Pixels) -> Div {
    div()
        .h_0()
        .invisible()
        .whitespace_nowrap()
        .text_size(size)
        .child(name.to_owned())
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
            (0.08 * (1. - self.reveal)).max(depth * 0.05)
        };
        let label = title_text(name, size * (0.76 + 0.24 * focus), blur, depth > 0.);
        div()
            .absolute()
            .left(TITLE_GUTTER)
            .when(!keep_sharp, |row| row.right_0())
            .when(keep_sharp, |row| row.max_w(size * TITLE_WIDTH_EM))
            .top(y)
            .h((size * 1.2).max(px(44.)))
            .flex()
            .items_center()
            .cursor_pointer()
            .text_color(cx.theme().foreground)
            .child(label)
            .opacity(if keep_sharp {
                1.
            } else {
                self.reveal * (0.57 + 0.43 * focus) * (1. - depth)
            })
    }
}

/// The blur stays anchored to the viewport, even when the library ends above it.
struct TitleViewport {
    bottom: f32,
}

impl TitleViewport {
    fn new(available: Pixels, height: Pixels, pitch: Pixels) -> Self {
        Self {
            bottom: ((available - height * 0.5) / pitch).clamp(0., MAX_BELOW + 0.5),
        }
    }

    fn visible_end(&self, position: f32, count: usize) -> usize {
        let last = (position + self.bottom).floor() as usize;
        (last + 1).min(count)
    }

    fn clear_until(&self) -> f32 {
        (self.bottom.floor() - 2.).max(0.)
    }

    fn fade_at(&self, row: f32) -> f32 {
        ((row - self.clear_until()) / 2.5).clamp(0., 1.)
    }

    fn row(&self, distance: f32, above: Pixels, pitch: Pixels, approach: Pixels) -> (Pixels, f32) {
        let y = above + above * distance.min(0.) + pitch * distance.max(0.);
        let depth = self.fade_at(distance);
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
