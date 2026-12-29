// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Keep the scroll anchor for variable-height rooms, inventories and area results.

use axlauncher_ui::prelude::*;
use axlauncher_ui::{AnyElement, ListAlignment, ListState, Scrollbar, Window, div, kit::list, px};

pub(super) fn state() -> ListState {
    ListState::new(0, ListAlignment::Top, px(80.))
}

pub(super) fn viewport(
    state: &ListState,
    render: impl FnMut(usize, &mut Window, &mut axlauncher_ui::App) -> AnyElement + 'static,
) -> AnyElement {
    div()
        .relative()
        .flex_1()
        .min_h_0()
        .w_full()
        .child(list(state.clone(), render).size_full())
        .child(
            div()
                .absolute()
                .right_0()
                .top_0()
                .bottom_0()
                .w(Scrollbar::width())
                .child(Scrollbar::vertical(state).viewport_from_layout()),
        )
        .into_any_element()
}
