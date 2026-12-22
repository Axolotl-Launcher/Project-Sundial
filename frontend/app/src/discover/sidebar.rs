// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Shared sections in project previews and full pages.

use crate::i18n::tr;
use axlauncher_ui::{ActiveTheme, App, Div, drawer_section, prelude::*, v_flex};

mod safety;
pub(super) use safety::Safety;

pub(super) fn section(title: &'static str, cx: &App) -> Div {
    section_surface(cx).child(drawer_section(tr(cx, title), None, cx))
}

pub(super) fn section_surface(cx: &App) -> Div {
    v_flex()
        .w_full()
        .min_w_0()
        .gap_3()
        .p_4()
        .rounded_xl()
        .bg(cx.theme().group_box)
        .border_1()
        .border_color(cx.theme().border)
        .text_sm()
        .text_color(cx.theme().foreground)
}
