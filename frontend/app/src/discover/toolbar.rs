// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Discover's category, search, filter and result controls.

use std::rc::Rc;

use axlauncher_core::desktop::content_catalog::{Query, SourceStatus};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, Anchor, AnyElement, App, Button, ButtonVariants, Context, DesignIcon, Div,
    Focusable, FontWeight, Icon, IntoElement, PageLayout, QuietMenu, QuietMenuItem, Role,
    SurfaceLevels, Window, active_filter_button, bare_search_input, control_shadow, div,
    filter_button, h_flex, px, quiet_dropdown, search_field, secondary_button,
};

use super::presentation::{
    CAPTION_TEXT, CONTROL_HEIGHT, CONTROL_TEXT, ResultLayout, SEARCH_HEIGHT,
};
use super::{Discover, Output, SearchOrder, sort_options, tr};
use crate::i18n::interpolate;

pub(super) mod filters;
mod more;

type IndexSelection = dyn Fn(&usize, &mut Window, &mut App);

fn segment(key: &'static str, active: bool, cx: &App) -> Button {
    Button::new(key)
        .ghost()
        .h(px(28.))
        .rounded_full()
        .when(active, |button| {
            button
                .bg(SurfaceLevels::current(cx).card)
                .shadow(control_shadow(cx))
        })
        .toggled(active)
}

impl Discover {
    pub(super) fn render_controls(
        &self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> impl IntoElement + use<> {
        let tools = h_flex().child(self.render_kinds(cx));
        let search = h_flex()
            .w_full()
            .gap_2()
            .child(self.render_provider(window, cx))
            .child(self.render_search(window, cx))
            .child(self.render_target(cx));
        PageLayout::new(window)
            .header(tr(cx, "navigation.discover"), tools, cx)
            .child(search)
            .child(self.render_filters(window, cx))
            .child(self.render_results_bar(cx))
    }

    fn render_search(&self, window: &Window, cx: &Context<'_, Self>) -> impl IntoElement + use<> {
        let focused = self.input.read(cx).focus_handle(cx).is_focused(window);
        search_field(focused, cx)
            .id("discover-search-field")
            .h(SEARCH_HEIGHT)
            .rounded_full()
            .px_3()
            .bg(SurfaceLevels::current(cx).card)
            .shadow(control_shadow(cx))
            .child(
                bare_search_input(&self.input, cx)
                    .id("catalog-query")
                    .text_size(CONTROL_TEXT)
                    .aria_label(tr(cx, "discover.search-terms")),
            )
    }

    pub(super) fn set_layout(&mut self, layout: ResultLayout, cx: &mut Context<'_, Self>) {
        if self.presentation.layout() != layout {
            self.presentation
                .set_layout(layout, self.result_projects().len());
            cx.notify();
        }
    }

    fn render_layout_toggle(&self, cx: &Context<'_, Self>) -> AnyElement {
        let layouts = [
            (ResultLayout::List, DesignIcon::List, "discover.layout.list"),
            (
                ResultLayout::Grid,
                DesignIcon::LayoutGrid,
                "discover.layout.grid",
            ),
        ];
        h_flex()
            .id("discover-layout")
            .h(CONTROL_HEIGHT)
            .rounded_full()
            .bg(axlauncher_ui::DiscoverColors::current(cx).track)
            .p(px(3.))
            .children(layouts.map(|(layout, icon, key)| self.layout_button(layout, icon, key, cx)))
            .into_any_element()
    }

    fn layout_button(
        &self,
        layout: ResultLayout,
        icon: DesignIcon,
        key: &'static str,
        cx: &Context<'_, Self>,
    ) -> Button {
        let active = self.presentation.layout() == layout;
        let color = if active {
            cx.theme().foreground
        } else {
            cx.theme().muted_foreground
        };
        segment(key, active, cx)
            .w(px(36.))
            .icon(Icon::new(icon).size_4().text_color(color))
            .accessibility_label(tr(cx, key))
            .tooltip(tr(cx, key))
            .on_click(cx.listener(move |view, _, _, cx| view.set_layout(layout, cx)))
    }

    /// The count, filters and lookup tools in the row above the results.
    fn render_results_bar(&self, cx: &Context<'_, Self>) -> Div {
        h_flex()
            .w_full()
            .flex_shrink_0()
            .gap_3()
            .justify_between()
            .child(
                h_flex()
                    .gap_2()
                    .flex_wrap()
                    .min_w_0()
                    .children(self.search_status(cx))
                    .children(self.render_instance_filter(cx)),
            )
            .child(self.render_trailing(cx))
    }

    fn search_status(&self, cx: &App) -> Option<AnyElement> {
        let label = if self.request.is_some() && !self.turning_page() {
            tr(cx, "discover.loading").to_owned()
        } else {
            self.result_count(cx)?
        };
        Some(
            div()
                .id("catalog-result-status")
                .debug_selector(|| "catalog-result-status".into())
                .role(Role::Status)
                .aria_label(label.clone())
                .min_w_0()
                .truncate()
                .text_size(CONTROL_TEXT)
                .font_weight(FontWeight::MEDIUM)
                .text_color(cx.theme().muted_foreground)
                .child(label)
                .into_any_element(),
        )
    }

    fn result_count(&self, cx: &App) -> Option<String> {
        let Some(Output::Search { pages, kind, .. }) = &self.output else {
            return None;
        };
        let (indices, total) = pages.result_count();
        let sources = pages
            .sources()
            .iter()
            .filter(|(_, state)| *state == SourceStatus::Ok)
            .count();
        if total == 0 && sources == 0 {
            return None;
        }
        let kind = super::project_labels::kind_label(*kind, cx);
        let estimated = sources > 1 && (indices.end as u64) < total;
        Some(count_label(kind, total, estimated, cx))
    }

    /// Sorting and cancellation stay available for both catalog and instance searches.
    fn render_trailing(&self, cx: &Context<'_, Self>) -> AnyElement {
        let cancel = (self.request.is_some() && !self.turning_page()).then(|| {
            secondary_button("catalog-cancel", false, cx)
                .h(CONTROL_HEIGHT)
                .rounded_full()
                .label(tr(cx, "discover.cancel"))
                .on_click(cx.listener(|view, _, _, cx| view.cancel(cx)))
        });
        h_flex()
            .flex_shrink_0()
            .gap_2()
            .children(cancel)
            .child(self.render_sort(cx))
            .child(self.render_layout_toggle(cx))
            .child(self.render_more(cx))
            .into_any_element()
    }

    fn render_sort(&self, cx: &Context<'_, Self>) -> AnyElement {
        let selected = displayed_order(self.order, self.result_term());
        let current = sort_options()
            .find(|(sort, _)| *sort == selected)
            .map_or("discover.sort.automatic", |(_, key)| key);
        let select: Rc<IndexSelection> = Rc::new(cx.listener(Self::select_sort));
        quiet_dropdown(
            Button::new("catalog-sort")
                .ghost()
                .rounded_full()
                .h(CONTROL_HEIGHT)
                .icon(DesignIcon::ArrowUpDown)
                .label(tr(cx, current))
                .accessibility_label(format!(
                    "{} · {}",
                    tr(cx, "discover.sort.label"),
                    tr(cx, current)
                ))
                .dropdown_caret(true),
            Anchor::TopLeft,
            false,
            move |menu, _, cx| sort_menu(menu, selected, &select, cx),
        )
    }

    fn result_term(&self) -> &str {
        if let Some(Query::Search { term, .. }) =
            self.request.as_ref().map(|pending| &pending.query)
        {
            return term;
        }
        match &self.output {
            Some(Output::Search { term, .. }) => term,
            _ => "",
        }
    }

    /// The pill that shows and toggles the instance's version and loader filter.
    fn render_instance_filter(&self, cx: &Context<'_, Self>) -> Option<AnyElement> {
        let (summary, active) = self.instance_filter_summary(cx)?;
        let id = "discover-instance-target-filters";
        let button = if active {
            active_filter_button(id, DesignIcon::Funnel, cx)
        } else {
            filter_button(id, DesignIcon::Funnel, cx)
        };
        let action = if active {
            "discover.clear-instance-filters"
        } else {
            "discover.restore-instance-filters"
        };
        Some(
            button
                .h(CONTROL_HEIGHT)
                .rounded_full()
                .max_w_full()
                .label(summary)
                .accessibility_label(tr(cx, action))
                .tooltip(tr(cx, action))
                .on_click(
                    cx.listener(|view, _, window, cx| view.toggle_instance_filters(window, cx)),
                )
                .into_any_element(),
        )
    }
}

fn displayed_order(order: SearchOrder, term: &str) -> SearchOrder {
    if order == SearchOrder::Automatic && term.trim().is_empty() {
        SearchOrder::Downloads
    } else {
        order
    }
}

fn count_label(kind: &str, total: u64, estimated: bool, cx: &App) -> String {
    let mut count = total.to_string();
    for index in (1..count.len()).rev().skip(2).step_by(3) {
        count.insert(index, ',');
    }
    if estimated {
        count.insert(0, '≈');
    }
    interpolate(
        tr(cx, "discover.result-count"),
        &[("kind", kind), ("count", &count)],
    )
}

fn sort_menu(
    mut menu: QuietMenu,
    selected: SearchOrder,
    select: &Rc<IndexSelection>,
    cx: &App,
) -> QuietMenu {
    menu = menu.min_w(px(164.));
    for (index, (sort, key)) in sort_options().enumerate() {
        let select = select.clone();
        let item = QuietMenuItem::new(tr(cx, key))
            .id(key)
            .checked(sort == selected);
        menu = menu.item(item.on_click(move |window, cx| select(&index, window, cx)));
    }
    menu
}

#[cfg(test)]
#[path = "../../../../tests/frontend/app/src/discover/toolbar.rs"]
mod tests;
