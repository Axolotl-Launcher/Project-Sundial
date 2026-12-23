// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Keep the grid cell fixed while its hovered face expands over adjacent rows.
use super::{CARD_RADIUS, Screenshot, Screenshots, marquee::Cards};
use crate::byte_size::byte_size;
use axlauncher_ui as gpui;
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, AnyElement, App, AvailableSpace, ClickEvent, Context, DesignIcon, Div, ElementId,
    Entity, Icon, IntoElement, Pixels, RenderOnce, Stateful, VirtualListScrollHandle, WeakEntity,
    Window, WindowExt, artwork_shadow, canvas, div, h_flex,
    kit::base::{ReducedMotion, Transition, transition},
    library, motion, point, px, size, v_flex,
};
use jiff::{Timestamp, tz::TimeZone};
use std::{
    cell::RefCell,
    rc::Rc,
    time::{Duration, Instant, SystemTime},
};

const HOVER_DELAY: Duration = Duration::from_millis(500);
const GAP_GRACE: Duration = Duration::from_millis(100);
pub(super) const HOVER_GROWTH: Pixels = px(9.);
pub(super) const HEIGHT_RATIO: f32 = 9. / 16.;
const CAPTION: Pixels = px(56.);
const DETAILS: Pixels = px(20.);

impl Screenshots {
    fn click_screenshot(
        &mut self,
        position: usize,
        event: &ClickEvent,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if let ClickEvent::Mouse(click) = event
            && super::marquee::moved(click.down.position, click.up.position)
        {
            return;
        }
        let modifiers = event.modifiers();
        if modifiers.control || modifiers.platform || modifiers.shift || self.selection.active() {
            self.select(position, modifiers.shift);
            cx.notify();
        } else {
            self.view_screenshot(position, window, cx);
        }
    }

    pub(super) fn card(
        &self,
        shot: &Screenshot,
        position: usize,
        cards: &Cards,
        cx: &Context<'_, Screenshots>,
    ) -> AnyElement {
        let frame = div()
            .id("screenshot-face")
            .group("screenshot")
            .cursor_pointer()
            .on_click(cx.listener(move |view, event, window, cx| {
                view.click_screenshot(position, event, window, cx);
            }));
        div()
            .id(ElementId::Name(shot.key().into()))
            .debug_selector(|| format!("screenshot:{}", shot.name()))
            .relative()
            .size_full()
            .min_w_0()
            .min_h_0()
            .child(CardFace {
                frame,
                preview: self.hover.clone(),
                scroll: self.scroll.clone(),
                bind_drag: Self::raised_card_drag(cards.clone(), cx),
                thumbnail: self.thumbnail(position, cx),
                toggle: self.selection_toggle(position, cx),
                name: shot.name().to_owned(),
                instance: shot.instance().name().to_owned(),
                modified: shot.modified(),
                bytes: shot.size(),
            })
            .into_any_element()
    }
}

#[derive(IntoElement)]
struct CardFace<F: FnOnce(Stateful<Div>) -> Stateful<Div> + 'static> {
    frame: Stateful<Div>,
    preview: HoverPreview,
    scroll: VirtualListScrollHandle,
    bind_drag: F,
    thumbnail: AnyElement,
    toggle: Div,
    name: String,
    instance: String,
    modified: Option<SystemTime>,
    bytes: Option<u64>,
}

// A virtualized card can disappear without a pointer exit.
#[derive(Clone, Default)]
pub(super) struct HoverPreview(Rc<RefCell<Option<Preview>>>);

struct Preview {
    card: WeakEntity<bool>,
    expires: Option<Instant>,
}

impl Preview {
    fn expired(&self, cx: &App) -> bool {
        self.expires
            .is_some_and(|end| cx.background_executor().now() >= end)
    }
}

impl HoverPreview {
    fn show(&self, card: &Entity<bool>) {
        self.0.replace(Some(Preview {
            card: card.downgrade(),
            expires: None,
        }));
    }

    fn change(&self, card: &Entity<bool>, over: bool, inside: bool, cx: &mut App) {
        card.write(cx, over);
        let mut active = self.0.borrow_mut();
        let Some(preview) = active.as_mut() else {
            return;
        };
        // The new card may receive its enter before the old card receives its exit.
        if !over && preview.card != *card {
            return;
        }
        if !over && inside {
            preview.expires = Some(cx.background_executor().now() + GAP_GRACE);
        } else if over && !preview.expired(cx) && preview.card.upgrade().is_some() {
            preview.card = card.downgrade();
            preview.expires = None;
        } else {
            *active = None;
        }
    }

    fn holds(&self, card: &Entity<bool>, window: &mut Window, cx: &App) -> bool {
        let preview = self.0.borrow();
        let Some(preview) = preview.as_ref() else {
            return false;
        };
        if preview.card != *card || preview.expired(cx) {
            return false;
        }
        if preview.expires.is_some() {
            window.request_animation_frame();
        }
        true
    }
}

fn expansion(hovered: bool, immediate: bool, window: &mut Window, cx: &mut App) -> f32 {
    let timing = if immediate {
        Transition::new(motion::SWAP_DURATION)
    } else if hovered {
        Transition::new(motion::ENTER_DURATION)
            .delay(HOVER_DELAY)
            .reduced_motion(ReducedMotion::Continue)
    } else {
        Transition::new(motion::EXIT_DURATION)
    };
    let value = transition("thumbnail-growth", f32::from(hovered), timing, window, cx);
    if value > 0. && window.has_active_dialog(cx) {
        return 0.;
    }
    if cx.reduce_motion() {
        return f32::from(value > 0.);
    }
    value
}

impl<F: FnOnce(Stateful<Div>) -> Stateful<Div> + 'static> CardFace<F> {
    fn details(&self, amount: f32, cx: &App) -> Div {
        let modified = self
            .modified
            .and_then(|time| Timestamp::try_from(time).ok());
        h_flex()
            .debug_selector(|| format!("shot-info:{}", self.name))
            .h(DETAILS * amount)
            .overflow_hidden()
            .opacity(amount)
            .text_xs()
            .text_color(cx.theme().muted_foreground)
            .gap_1()
            .when_some(modified, |row, time| {
                row.child(Icon::new(DesignIcon::Clock).size(px(12.))).child(
                    time.to_zoned_datetime(TimeZone::system())
                        .strftime("%Y-%m-%d %H:%M")
                        .to_string(),
                )
            })
            .child(div().flex_1())
            .children(self.bytes.map(byte_size))
    }

    fn caption(&self, visible: f32, amount: f32, cx: &App) -> Div {
        v_flex()
            .debug_selector(|| format!("caption:{}", self.name))
            .absolute()
            .bottom(px(-16.) * (1. - visible))
            .opacity(visible)
            .rounded_b(CARD_RADIUS)
            .w_full()
            .h(CAPTION + DETAILS * amount)
            .px_3()
            .justify_center()
            .bg(library::surface(cx).opacity(0.94 + 0.06 * amount))
            .child(div().truncate().text_sm().child(self.name.clone()))
            .child(
                div()
                    .truncate()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(self.instance.clone()),
            )
            .when(amount > 0., |bar| bar.child(self.details(amount, cx)))
    }
}

impl<F: FnOnce(Stateful<Div>) -> Stateful<Div> + 'static> RenderOnce for CardFace<F> {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let hovered = window.use_keyed_state("hovered", cx, |_, _| false);
        let immediate = self.preview.holds(&hovered, window, cx);
        let over = *hovered.read(cx) || immediate;
        let progress = motion::surface_progress("caption", over, window, cx);
        let amount = expansion(over, immediate, window, cx);
        if over && !immediate && amount > 0. {
            self.preview.show(&hovered);
        }
        let below = (CAPTION + DETAILS) * amount;
        let caption = progress.map(|visible| self.caption(visible, amount, cx));
        let face = self
            .frame
            .size_full()
            .relative()
            .rounded(CARD_RADIUS)
            .overflow_hidden()
            .bg(library::surface(cx))
            .on_hover(move |over, window, cx| {
                let inside = self.scroll.bounds().contains(&window.mouse_position())
                    && !window.has_active_dialog(cx);
                self.preview.change(&hovered, *over, inside, cx);
            })
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .bottom(below)
                    .child(self.thumbnail),
            )
            .children(caption)
            .child(self.toggle);
        if amount <= 0. {
            return face.into_any_element();
        }
        let face = (self.bind_drag)(face);
        expanded_card(face, amount, below, over, cx)
    }
}

fn expanded_card(
    face: Stateful<Div>,
    amount: f32,
    below: Pixels,
    over: bool,
    cx: &App,
) -> AnyElement {
    let mut shadows = artwork_shadow(cx);
    for shadow in &mut shadows {
        shadow.color = shadow.color.opacity(amount);
    }
    let face = face.shadow(shadows);
    let growth = if cx.reduce_motion() {
        Pixels::ZERO
    } else {
        HOVER_GROWTH * amount
    };
    canvas(
        move |bounds, window, cx| {
            let mask = window.content_mask();
            let height = growth * HEIGHT_RATIO;
            let width = bounds.size.width + growth * 2.;
            let total = bounds.size.height + height * 2. + below;
            let top = (bounds.top() - height)
                .min(mask.bounds.bottom() - total)
                .max(mask.bounds.top());
            let origin = point(bounds.left() - growth, top);
            let mut card = face.w(width).h(total).into_any_element();
            card.layout_as_root(size(width, total).map(AvailableSpace::Definite), window, cx);
            window.defer_draw(card, origin, usize::from(over), Some(mask));
        },
        |_, (), _, _| {},
    )
    .size_full()
    .into_any_element()
}
