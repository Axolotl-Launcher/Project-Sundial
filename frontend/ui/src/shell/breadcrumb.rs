// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Page and directory paths with a compact menu for intermediate folders.
use super::TitleNavigation;
use crate::prelude::*;
use crate::{
    ActiveTheme, Anchor, AnyElement, App, Button, ButtonVariants, DesignIcon, Div, ElementId, Icon,
    IconName, IntoElement, QuietMenuItem, SharedString, Sizable, Window, div, h_flex, px,
    quiet_dropdown,
};
use crate::{motion, tokens};
use std::rc::Rc;

pub(super) fn title_path(nav: TitleNavigation, window: &mut Window, cx: &mut App) -> Div {
    let progress = motion::surface_progress("title-back", nav.back.is_some(), window, cx);
    h_flex()
        .h_full()
        .min_w_0()
        .flex_shrink_1()
        .ml_2p5()
        .mr_2()
        .child(
            div()
                .debug_selector(|| "title-path-divider".into())
                .w(px(1.))
                .h(px(17.))
                .mr_1p5()
                .bg(cx.theme().border)
                .flex_shrink_0(),
        )
        .children(progress.map(|p| back_slot(nav.back, p, cx)))
        // Centering the top margin lowers the smaller glyphs by one logical pixel.
        .child(nav.trail.mt(px(2.)))
}

fn back_slot(back: Option<Button>, progress: f32, cx: &App) -> Div {
    let side = tokens::COMPACT_BUTTON_HEIGHT;
    let slot = h_flex()
        .debug_selector(|| "title-back-slot".into())
        .w((side + px(8.)) * progress)
        .justify_end()
        .h_full()
        .flex_shrink_0()
        .overflow_hidden()
        .opacity(progress);
    let content = h_flex().pl(px(4.));
    match back {
        Some(button) => slot.child(content.child(button.flex_shrink_0().mr_1())),
        // Keep only the glyph during exit so the old action cannot receive focus or clicks.
        None => slot.child(
            content.child(
                h_flex()
                    .size(side)
                    .mr_1()
                    .flex_shrink_0()
                    .justify_center()
                    .child(
                        Icon::new(DesignIcon::ArrowLeft)
                            .size(tokens::MENU_ICON_SIZE)
                            .text_color(cx.theme().muted_foreground),
                    ),
            ),
        ),
    }
}

pub fn breadcrumb_item(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    current: bool,
    cx: &App,
) -> Button {
    let text = label.into();
    let color = if current {
        cx.theme().foreground
    } else {
        cx.theme().muted_foreground
    };
    Button::new(id)
        .ghost()
        .small()
        .h(crate::tokens::SMALL_BUTTON_HEIGHT)
        .rounded(px(8.))
        .px_2()
        .min_w_0()
        .max_w(px(236.))
        .flex_shrink_1()
        .text_color(color)
        .font_weight(if current {
            crate::FontWeight::SEMIBOLD
        } else {
            crate::FontWeight::MEDIUM
        })
        .label(text.clone())
        .tooltip(text)
        .toggled(current)
        .tab_stop(!current)
}

pub fn breadcrumb(items: impl IntoIterator<Item = Button>, cx: &App) -> Div {
    trail(items.into_iter().map(AnyElement::from), cx)
}

fn trail(items: impl IntoIterator<Item = AnyElement>, cx: &App) -> Div {
    let mut row = h_flex().min_w_0().gap_0p5().flex_shrink_1();
    for (index, item) in items.into_iter().enumerate() {
        if index > 0 {
            row = row.child(
                div().flex_shrink_0().child(
                    Icon::new(IconName::ChevronRight)
                        .size(px(13.))
                        .text_color(cx.theme().muted_foreground.opacity(0.65)),
                ),
            );
        }
        row = row.child(item);
    }
    row
}

/// Each destination comes from the caller's navigation model, including menu items.
pub fn folder_trail<T: 'static>(
    id: &'static str,
    folders: Vec<(String, T)>,
    more: &'static str,
    navigate: impl Fn(&T, &mut Window, &mut App) + 'static,
    cx: &App,
) -> Div {
    let folders = Rc::new(folders);
    let navigate = Rc::new(navigate);
    let len = folders.len();
    let mut items = Vec::new();
    for (index, (label, _)) in folders.iter().enumerate() {
        if len > 4 && index == 1 {
            items.push(overflow(id, folders.clone(), navigate.clone(), more, cx));
        }
        if len > 4 && index > 0 && index < len - 2 {
            continue;
        }
        let current = index + 1 == len;
        let mut button = breadcrumb_item((id, index), label.clone(), current, cx)
            .debug_selector(move || format!("{id}-{index}"));
        if index == 0 {
            button = button.icon(DesignIcon::Folder).flex_shrink_0();
        }
        if !current {
            let route = folders.clone();
            let go = navigate.clone();
            button = button.on_click(move |_, window, cx| visit(&route, index, &*go, window, cx));
        }
        items.push(button.into_any_element());
    }
    trail(items, cx)
}

fn visit<T>(
    folders: &[(String, T)],
    index: usize,
    navigate: &impl Fn(&T, &mut Window, &mut App),
    window: &mut Window,
    cx: &mut App,
) {
    if let Some((_, target)) = folders.get(index) {
        navigate(target, window, cx);
    }
}

fn overflow<T: 'static, F: Fn(&T, &mut Window, &mut App) + 'static>(
    id: &'static str,
    folders: Rc<Vec<(String, T)>>,
    navigate: Rc<F>,
    more: &'static str,
    cx: &App,
) -> AnyElement {
    let trigger = crate::square_icon_button(
        (ElementId::from(id), "more"),
        DesignIcon::Ellipsis,
        more,
        false,
        cx,
    )
    .debug_selector(move || format!("{id}-more"))
    .flex_shrink_0();
    quiet_dropdown(trigger, Anchor::TopLeft, false, move |menu, _, _| {
        folders
            .iter()
            .enumerate()
            .take(folders.len() - 2)
            .skip(1)
            .fold(
                menu.max_h(px(320.)).scrollable(true),
                |menu, (index, (label, _))| {
                    let route = folders.clone();
                    let go = navigate.clone();
                    menu.item(
                        QuietMenuItem::new(label.clone())
                            .id((id, index))
                            .icon(DesignIcon::Folder)
                            .on_click(move |window, cx| visit(&route, index, &*go, window, cx)),
                    )
                },
            )
    })
}
