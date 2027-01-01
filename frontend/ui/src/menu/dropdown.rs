// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use crate::{
    Anchor, AnyElement, AppContext as _, Button, Context, Disableable, ElementId,
    InteractiveElement, IntoElement, Window,
};

use super::{QuietMenu, anchored::anchored_view_popup};

pub fn quiet_dropdown(
    mut trigger: Button,
    anchor: Anchor,
    disabled: bool,
    build: impl Fn(QuietMenu, &mut Window, &mut Context<'_, QuietMenu>) -> QuietMenu + 'static,
) -> AnyElement {
    if disabled {
        return trigger.disabled(true).into_any_element();
    }
    let id = trigger
        .interactivity()
        .element_id
        .clone()
        .unwrap_or_else(|| ElementId::Name("quiet-dropdown".into()));
    anchored_view_popup(id, trigger, anchor, false, move |window, cx| {
        cx.new(|cx| build(QuietMenu::new(cx), window, cx))
    })
}
