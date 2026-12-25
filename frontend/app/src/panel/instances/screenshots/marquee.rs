// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Hit-test only the rows painted by the current virtual list.
use super::{Screenshots, selection::Drag};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, Bounds, Context, Div, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
    Pixels, Point, Stateful, Window, div, point, px,
};
use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet},
    rc::Rc,
};

#[derive(Clone, Default)]
pub(super) struct Cards(Rc<RefCell<BTreeMap<usize, Bounds<Pixels>>>>);

impl Screenshots {
    pub(super) fn raised_card_drag(
        cards: Cards,
        cx: &Context<'_, Self>,
    ) -> impl FnOnce(Stateful<Div>) -> Stateful<Div> + 'static {
        let start = cx.listener(Self::start_box);
        let drag = cx.listener(move |view, event, _, cx| view.move_box(event, &cards, cx));
        // An expanded card shields the row beneath it and handles the drag itself.
        move |face| {
            face.block_mouse_except_scroll()
                .on_mouse_down(MouseButton::Left, start)
                .on_mouse_move(drag)
        }
    }
}

impl Cards {
    pub(super) fn row(&self, start: usize, row: Div) -> Div {
        let cards = self.clone();
        row.on_children_prepainted(move |bounds, _, _| {
            cards.0.borrow_mut().extend((start..).zip(bounds));
        })
    }
}

pub(super) fn moved(start: Point<Pixels>, end: Point<Pixels>) -> bool {
    let delta = end - start;
    delta.x.abs().max(delta.y.abs()) >= px(5.)
}

impl Screenshots {
    pub(super) fn marquee(&self, cards: Cards, list: Div, cx: &Context<'_, Screenshots>) -> Div {
        let area = self.selection.drag.as_ref().and_then(|drag| drag.area);
        list.on_mouse_down(MouseButton::Left, cx.listener(Screenshots::start_box))
            .on_mouse_move(cx.listener(move |view, event, _, cx| view.move_box(event, &cards, cx)))
            .on_mouse_up(MouseButton::Left, cx.listener(Screenshots::end_box))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Screenshots::end_box))
            .when_some(area, |list, area| {
                let offset = area.origin - self.scroll.bounds().origin;
                let color = cx.theme().primary;
                list.child(
                    div()
                        .absolute()
                        .left(offset.x)
                        .top(offset.y)
                        .w(area.size.width)
                        .h(area.size.height)
                        .border_1()
                        .border_color(color)
                        .bg(color.opacity(0.14)),
                )
            })
    }
}

impl Screenshots {
    fn start_box(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.focus.focus(window, cx);
        let selection = &mut self.selection;
        let extend = event.modifiers.control || event.modifiers.platform || event.modifiers.shift;
        selection.drag = Some(Drag {
            origin: event.position,
            base: if extend {
                selection.positions.clone()
            } else {
                BTreeSet::new()
            },
            area: None,
        });
    }

    fn move_box(&mut self, event: &MouseMoveEvent, cards: &Cards, cx: &mut Context<'_, Self>) {
        let selection = &mut self.selection;
        let Some(drag) = &mut selection.drag else {
            return;
        };
        if event.pressed_button != Some(MouseButton::Left) {
            selection.drag = None;
            cx.notify();
            return;
        }
        let end = event.position;
        let start = drag.origin;
        if drag.area.is_none() && !moved(start, end) {
            return;
        }
        let bounds = Bounds::from_corners(start.min(&end), start.max(&end) + point(px(1.), px(1.)));
        drag.area = Some(bounds);
        selection.positions.clone_from(&drag.base);
        selection.positions.extend(
            cards
                .0
                .borrow()
                .iter()
                .filter_map(|(&i, card)| bounds.intersects(card).then_some(i)),
        );
        selection.anchor = selection.positions.last().copied();
        selection.exported = false;
        cx.notify();
    }

    fn end_box(&mut self, _: &MouseUpEvent, _: &mut Window, cx: &mut Context<'_, Self>) {
        if self
            .selection
            .drag
            .take()
            .is_some_and(|drag| drag.area.is_some())
        {
            cx.notify();
        }
    }
}
