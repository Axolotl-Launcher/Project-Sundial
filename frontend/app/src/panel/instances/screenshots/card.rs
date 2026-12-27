// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Zoom thumbnails in place and slide the open caption between grid cells.
use super::{
    CARD_RADIUS, Screenshot, Screenshots,
    hover::{Hover, HoverPreview, Sample, Slide},
    marquee::Cards,
};
use crate::byte_size::byte_size;
use axlauncher_ui as gpui;
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, AnyElement, App, AvailableSpace, Bounds, ClickEvent, Context, DesignIcon, Div,
    ElementId, Icon, IntoElement, Pixels, RenderOnce, Stateful, VirtualListScrollHandle, Window,
    WindowExt, artwork_shadow, canvas, div, h_flex, library, point, px, size, v_flex,
};
use jiff::{Timestamp, tz::TimeZone};
use std::time::SystemTime;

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
                thumbnail: self.thumbnails.read(cx).render(
                    self.visible[position],
                    position,
                    CARD_RADIUS,
                    cx,
                ),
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
        let hovered = window.use_keyed_state("hovered", cx, |_, _| Hover::default());
        let Sample {
            visible,
            amount,
            zoom,
            slide,
        } = self.preview.sample(&hovered, window, cx);
        let caption = (visible > 0.).then(|| self.caption(visible, amount, cx));
        let frame = self
            .frame
            .size_full()
            .relative()
            .on_hover(move |over, window, cx| {
                let inside = self.scroll.bounds().contains(&window.mouse_position())
                    && !window.has_active_dialog(cx);
                self.preview.change(&hovered, *over, inside, cx);
            });
        let image = div()
            .absolute()
            .inset_0()
            .bottom((CAPTION + DETAILS) * amount)
            .rounded(CARD_RADIUS)
            .overflow_hidden()
            .bg(library::surface(cx))
            .child(self.thumbnail);
        if amount <= 0. && zoom <= 0. {
            return frame
                .rounded(CARD_RADIUS)
                .overflow_hidden()
                .child(image)
                .children(caption)
                .child(self.toggle)
                .into_any_element();
        }
        let frame = (self.bind_drag)(frame);
        let raised = RaisedCard {
            image,
            caption,
            toggle: self.toggle,
            slide,
            amount,
            zoom,
        };
        raised.render(frame)
    }
}

struct RaisedCard {
    image: Div,
    caption: Option<Div>,
    toggle: Div,
    slide: Slide,
    amount: f32,
    zoom: f32,
}

impl RaisedCard {
    fn render(self, frame: Stateful<Div>) -> AnyElement {
        canvas(
            move |bounds, window, cx| self.draw(frame, bounds, window, cx),
            |_, (), _, _| {},
        )
        .size_full()
        .into_any_element()
    }

    fn draw(self, frame: Stateful<Div>, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
        let below = (CAPTION + DETAILS) * self.amount;
        let mut shadows = artwork_shadow(cx);
        for shadow in &mut shadows {
            shadow.color = shadow.color.opacity(self.zoom);
        }
        let image = self.image.shadow(shadows);
        let growth = HOVER_GROWTH * self.zoom;
        let reserve = if cx.reduce_motion() {
            below
        } else {
            (CAPTION + DETAILS) * self.zoom
        };
        let bar_growth = if cx.reduce_motion() {
            Pixels::ZERO
        } else {
            HOVER_GROWTH * self.amount
        };
        let mask = window.content_mask();
        let height = growth * HEIGHT_RATIO;
        let width = bounds.size.width + growth * 2.;
        let image_height = bounds.size.height + height * 2.;
        let total = image_height + below;
        let top = (bounds.top() - height)
            .min(mask.bounds.bottom() - image_height - reserve)
            .max(mask.bounds.top());
        let origin = point(bounds.left() - growth, top);
        let mut frame = frame.w(width).h(total).child(image);
        if let Some(caption) = self.caption {
            let target = point(
                bounds.left() - bar_growth,
                (bounds.bottom() + bar_growth * HEIGHT_RATIO).min(mask.bounds.bottom() - below),
            );
            let position = self.slide.position(target, window, cx) - origin;
            let bar = div()
                .absolute()
                .overflow_hidden()
                .rounded_b(CARD_RADIUS)
                .left(position.x)
                .top(position.y - image_height)
                .w(bounds.size.width + bar_growth * 2.)
                .h(total)
                .child(caption);
            frame = frame.child(bar);
        }
        let mut card = frame.child(self.toggle).into_any_element();
        card.layout_as_root(size(width, total).map(AvailableSpace::Definite), window, cx);
        window.defer_draw(card, origin, usize::from(self.amount > 0.), Some(mask));
    }
}
