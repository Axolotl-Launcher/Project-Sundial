// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::Review;
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    Anchor, AnyElement, App, Context, Div, ElementId, NoteTone, QuietMenuItem, Window,
    cart_field_trigger, cart_row_status, div, h_flex, quiet_dropdown,
};

pub(super) fn picker(
    id: impl Into<ElementId>,
    label: String,
    selected: Option<usize>,
    choices: Vec<String>,
    choose: impl Fn(&mut Review, usize, &mut Window, &mut Context<'_, Review>) + Copy + 'static,
    cx: &Context<'_, Review>,
) -> AnyElement {
    let trigger = cart_field_trigger(id, label, None, false, cx);
    let view = cx.entity().downgrade();
    quiet_dropdown(trigger, Anchor::TopLeft, false, move |mut menu, _, _| {
        for (index, label) in choices.iter().enumerate() {
            let view = view.clone();
            menu = menu.item(
                QuietMenuItem::new(label.clone())
                    .checked(selected == Some(index))
                    .on_click(move |window, cx| {
                        if let Some(form) = view.upgrade() {
                            form.update(cx, |form, cx| choose(form, index, window, cx));
                            cx.refresh_windows();
                        }
                    }),
            );
        }
        menu
    })
}

pub(super) fn file_row(name: &str, kind: &str, cx: &App) -> Div {
    h_flex()
        .gap_2()
        .w_full()
        .child(div().min_w_0().flex_1().truncate().child(name.to_owned()))
        .child(cart_row_status(kind.to_owned(), NoteTone::Muted, cx))
}
