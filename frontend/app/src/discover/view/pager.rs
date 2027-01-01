// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_ui::kit::base::{Pagination, PaginationItem, PaginationState};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, Anchor, AnyElement, App, Button, ButtonVariants, Context, DesignIcon, Disableable,
    ElementId, Icon, IconName, IntoElement, PageLayout, QuietMenuItem, Sizable, Window,
    compact_secondary_button, h_flex, px, quiet_dropdown, square_icon_button, tonal_button,
};

use super::super::pagination::PageTurn;
use super::{Discover, tr};
use crate::i18n::interpolate;

impl Discover {
    pub(super) fn render_pager(
        &self,
        window: &Window,
        cx: &Context<'_, Self>,
    ) -> Option<AnyElement> {
        let (current, total) = self.page_numbers()?;
        if total < 2 {
            return None;
        }
        let compact = window.viewport_size().width < px(800.);
        let select = cx.listener(|view, number: &usize, window, cx| {
            view.go_to_page(*number, window, cx);
        });
        let visible = if compact || total >= 10_000 {
            5
        } else if current <= 3 || total - current < 3 {
            9
        } else if total >= 1_000 {
            5
        } else {
            7
        };
        let state = PaginationState::new(current, total)
            .visible_pages(visible)
            .disabled(self.request.is_some())
            .on_change(move |number, window, cx| select(&number, window, cx));
        let previous = Self::previous_button(&state, compact, cx);
        let next = self.next_button(&state, compact, cx);
        let loading = self.page_turn.loading();
        let links = h_flex()
            .flex_1()
            .min_w_0()
            .justify_center()
            .gap_1()
            .children(
                state
                    .items()
                    .into_iter()
                    .map(|item| page_item(item, &state, loading, cx)),
            );
        let controls = h_flex()
            .w_full()
            .max_w(px(620.))
            .gap_2()
            .child(previous)
            .child(links)
            .child(next);
        Some(
            Pagination::new("catalog-pagination", state)
                .accessibility_label(tr(cx, "discover.pages"))
                .flex()
                .flex_row()
                .items_center()
                .justify_center()
                .w_full()
                .flex_shrink_0()
                .h(px(54.))
                .px(PageLayout::new(window, cx).inset())
                .bg(cx.theme().background)
                .rounded_b(axlauncher_ui::PAGE_RADIUS)
                .border_t_1()
                .border_color(cx.theme().border)
                .child(controls)
                .into_any_element(),
        )
    }

    fn previous_button(state: &PaginationState, compact: bool, cx: &Context<'_, Self>) -> Button {
        let label = tr(cx, "discover.previous-page");
        let target = state.previous_page();
        let disabled = state.is_disabled() || target.is_none();
        let id = "catalog-previous-page";
        let button = if compact {
            square_icon_button(id, IconName::ChevronLeft, label, false, cx).disabled(disabled)
        } else {
            compact_secondary_button(id, disabled, cx)
                .icon(IconName::ChevronLeft)
                .label(label)
        };
        let state = state.clone();
        button.flex_shrink_0().when_some(target, |button, number| {
            button.on_click(move |_, window, cx| state.request_page(number, window, cx))
        })
    }

    fn next_button(
        &self,
        state: &PaginationState,
        compact: bool,
        cx: &Context<'_, Self>,
    ) -> Button {
        if self.turning_page() {
            return Self::cancel_page_button(compact, cx);
        }
        let target = match self.page_turn {
            PageTurn::Failed(number, _) | PageTurn::Continue(number) => Some(number),
            _ => state.next_page(),
        };
        let disabled = state.is_disabled() || target.is_none();
        let label = tr(cx, "discover.next-page");
        let id = "catalog-next-page";
        let button =
            match &self.page_turn {
                PageTurn::Failed(number, reason) => compact_secondary_button(id, disabled, cx)
                    .icon(IconName::RefreshCw)
                    .label(page_label("discover.retry-page", *number, cx))
                    .tooltip(format!(
                        "{}\n{reason}",
                        page_label("discover.page-failed", *number, cx)
                    )),
                PageTurn::Continue(_) => compact_secondary_button(id, disabled, cx)
                    .label(tr(cx, "discover.continue-page")),
                _ if compact => square_icon_button(id, IconName::ChevronRight, label, false, cx)
                    .disabled(disabled),
                _ => compact_secondary_button(id, disabled, cx)
                    .accessibility_label(label)
                    .child(
                        h_flex()
                            .gap_1p5()
                            .child(label)
                            .child(Icon::new(IconName::ChevronRight).size_4()),
                    ),
            };
        let state = state.clone();
        button.flex_shrink_0().when_some(target, |button, number| {
            button.on_click(move |_, window, cx| state.request_page(number, window, cx))
        })
    }

    fn cancel_page_button(compact: bool, cx: &Context<'_, Self>) -> Button {
        let id = "catalog-cancel-page";
        let label = tr(cx, "discover.cancel");
        let cancel = if compact {
            square_icon_button(id, IconName::Close, label, false, cx)
        } else {
            compact_secondary_button(id, false, cx)
                .icon(IconName::Close)
                .label(label)
        };
        cancel.on_click(cx.listener(|view, _, _, cx| view.cancel(cx)))
    }
}

fn page_item(
    item: PaginationItem,
    state: &PaginationState,
    loading: Option<usize>,
    cx: &App,
) -> AnyElement {
    let state = state.clone();
    match item {
        PaginationItem::Page(number) => {
            let selected = number == state.current_page();
            let id = if number == 1 {
                ElementId::from("catalog-first-page")
            } else {
                ElementId::named_usize("catalog-page", number)
            };
            if loading == Some(number) {
                let message = page_label("discover.loading-page", number, cx);
                return Button::new(id)
                    .ghost()
                    .small()
                    .size(axlauncher_ui::BUTTON_HEIGHT)
                    .loading(true)
                    .accessibility_label(message.clone())
                    .tooltip(message)
                    .into_any_element();
            }
            let label = if number == 1 {
                tr(cx, "discover.first-page").to_owned()
            } else {
                page_label("discover.page-number", number, cx)
            };
            let button = if selected {
                tonal_button(id, false, cx)
            } else {
                Button::new(id).ghost().disabled(state.is_disabled())
            };
            button
                .small()
                .min_w(axlauncher_ui::BUTTON_HEIGHT)
                .h(axlauncher_ui::BUTTON_HEIGHT)
                .px_1p5()
                .rounded_full()
                .label(number.to_string())
                .accessibility_label(label)
                .toggled(selected)
                .when(!selected, |button| {
                    button.on_click(move |_, window, cx| state.request_page(number, window, cx))
                })
                .into_any_element()
        }
        PaginationItem::Ellipsis(range) if loading.is_some_and(|page| range.contains(&page)) => {
            page_item(
                PaginationItem::Page(loading.unwrap_or(range.start)),
                &state,
                loading,
                cx,
            )
        }
        PaginationItem::Ellipsis(range) if range.len() == 1 => {
            page_item(PaginationItem::Page(range.start), &state, loading, cx)
        }
        PaginationItem::Ellipsis(range) => page_menu(range, state, cx),
    }
}

fn page_menu(range: std::ops::Range<usize>, state: PaginationState, cx: &App) -> AnyElement {
    let trigger = square_icon_button(
        ("catalog-pages-gap", range.start),
        DesignIcon::Ellipsis,
        tr(cx, "discover.jump-page"),
        false,
        cx,
    );
    quiet_dropdown(
        trigger,
        Anchor::BottomCenter,
        state.is_disabled(),
        move |menu, window, cx| {
            let menu = menu.scrollable(true).max_h(px(260.));
            let add_item =
                |menu: axlauncher_ui::QuietMenu, number| menu.item(jump_item(number, &state, cx));
            if range.len() <= 12 {
                return range.clone().fold(menu.min_w(px(120.)), add_item);
            }
            let state = state.clone();
            let gap = range.clone();
            menu.min_w(px(180.)).search_items(
                tr(cx, "discover.jump-page"),
                move |query, cx| {
                    jump_numbers(gap.clone(), state.total_pages(), query)
                        .into_iter()
                        .map(|number| jump_item(number, &state, cx))
                        .collect()
                },
                window,
                cx,
            )
        },
    )
}

fn jump_numbers(range: std::ops::Range<usize>, total: usize, query: &str) -> Vec<usize> {
    if !query.is_empty() {
        return query
            .parse()
            .ok()
            .filter(|n| (1..=total).contains(n))
            .into_iter()
            .collect();
    }
    let first = range.start;
    let last = range.end - 1;
    let middle = first.midpoint(last);
    vec![
        first,
        first.midpoint(middle),
        middle,
        middle.midpoint(last),
        last,
    ]
}

fn jump_item(number: usize, state: &PaginationState, cx: &App) -> QuietMenuItem {
    let state = state.clone();
    QuietMenuItem::new(page_label("discover.page-number", number, cx))
        .id(("catalog-jump", number))
        .on_click(move |window, cx| state.request_page(number, window, cx))
}

fn page_label(key: &'static str, number: usize, cx: &App) -> String {
    interpolate(tr(cx, key), &[("page", &number.to_string())])
}
