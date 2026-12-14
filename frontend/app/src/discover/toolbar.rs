// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Discover's header: the title, kind tabs and layout toggle on the first
//! row; the source, query and install target on the second; the result
//! count, lookup tools and sort above the results.

use std::rc::Rc;

use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, Anchor, AnyElement, App, CatalogMark, Context, DesignIcon, Focusable, Icon,
    IntoElement, QuietMenu, QuietMenuItem, QuietTabs, Window, active_filter_button,
    bare_search_input, discover_title, div, filter_button, h_flex, quiet_dropdown, search_field,
    secondary_button, shortcut_hint, source_trigger, toolbar_divider, v_flex,
};

use super::presentation::ResultLayout;
use super::scope::{SCOPES, scope_label};
use super::{Discover, Mode, Output, Provider, SearchOrder, SearchScope, sort_options, tr};
use crate::i18n::interpolate;

/// Horizontal inset of the page content.
pub(super) const PAGE_INSET: axlauncher_ui::Pixels = axlauncher_ui::px(30.);
type IndexSelection = dyn Fn(&usize, &mut Window, &mut App);

impl Discover {
    pub(super) fn render_controls(
        &self,
        window: &Window,
        cx: &Context<'_, Self>,
    ) -> impl IntoElement + use<> {
        v_flex()
            .w_full()
            .flex_shrink_0()
            .px(PAGE_INSET)
            .pt_3p5()
            .gap_4()
            .child(
                h_flex()
                    .w_full()
                    .items_start()
                    .gap_6()
                    .child(discover_title(tr(cx, "navigation.discover"), cx))
                    .child(div().min_w_0().flex_1().child(self.render_kinds(cx)))
                    .child(div().flex_shrink_0().child(self.render_layout_toggle(cx))),
            )
            .child(
                h_flex()
                    .w_full()
                    .gap_3p5()
                    .child(self.render_search(window, cx))
                    .child(self.render_target(cx)),
            )
    }

    fn render_search(&self, window: &Window, cx: &Context<'_, Self>) -> impl IntoElement + use<> {
        let aggregate = self.lookup_scope() == SearchScope::All;
        let focused = self.input.read(cx).focus_handle(cx).is_focused(window);
        let field = search_field(focused, cx)
            .id("discover-search-field")
            .when(!aggregate, |field| field.child(self.render_provider(cx)))
            .child(
                bare_search_input(&self.input, cx)
                    .id("catalog-query")
                    .aria_label(tr(cx, self.input_label())),
            )
            .child(shortcut_hint("/", cx).mr_1p5());
        h_flex()
            .min_w_0()
            .flex_1()
            .gap_3()
            .when(aggregate, |row| row.child(self.render_provider(cx)))
            .child(field)
    }

    pub(super) fn set_layout(&mut self, layout: ResultLayout, cx: &mut Context<'_, Self>) {
        if self.presentation.layout() != layout {
            self.presentation
                .set_layout(layout, self.result_projects().len());
            cx.notify();
        }
    }

    fn choose_layout(&mut self, index: &usize, _: &mut Window, cx: &mut Context<'_, Self>) {
        let layout = if *index == 0 {
            ResultLayout::List
        } else {
            ResultLayout::Grid
        };
        self.set_layout(layout, cx);
    }

    fn render_layout_toggle(&self, cx: &Context<'_, Self>) -> AnyElement {
        let selected = usize::from(self.presentation.layout() == ResultLayout::Grid);
        QuietTabs::segmented("discover-layout")
            .tab(
                Some(Icon::new(DesignIcon::List)),
                tr(cx, "discover.layout.list"),
            )
            .tab(
                Some(Icon::new(DesignIcon::LayoutGrid)),
                tr(cx, "discover.layout.grid"),
            )
            .selected_index(selected)
            .on_change(cx.listener(Self::choose_layout))
            .into_any_element()
    }

    /// The count, filters and lookup tools in the row above the results.
    pub(super) fn render_results_bar(&self, cx: &Context<'_, Self>) -> impl IntoElement + use<> {
        h_flex()
            .w_full()
            .flex_shrink_0()
            .px(PAGE_INSET)
            .pt_4()
            .pb_3()
            .gap_3()
            .justify_between()
            .child(
                h_flex()
                    .gap_3()
                    .min_w_0()
                    .children(self.result_count(cx))
                    .children(self.render_instance_filter(cx)),
            )
            .child(self.render_trailing(cx))
    }

    fn result_count(&self, cx: &App) -> Option<AnyElement> {
        let Some(Output::Search { page, kind, .. }) = &self.output else {
            return None;
        };
        let key = if page.next.is_some() {
            "discover.result-count-more"
        } else {
            "discover.result-count"
        };
        let label = interpolate(
            tr(cx, key),
            &[
                ("count", &page.items.len().to_string()),
                ("kind", super::project_labels::kind_label(*kind, cx)),
            ],
        );
        Some(
            div()
                .flex_shrink_0()
                .text_sm()
                .font_weight(axlauncher_ui::FontWeight::MEDIUM)
                .text_color(cx.theme().muted_foreground)
                .child(label)
                .into_any_element(),
        )
    }

    /// The lookup mode and sort, or cancel while a lookup runs.
    fn render_trailing(&self, cx: &Context<'_, Self>) -> AnyElement {
        let cancel = self.request.is_some().then(|| {
            secondary_button("catalog-cancel", false, cx)
                .label(tr(cx, "discover.cancel"))
                .on_click(cx.listener(|view, _, _, cx| view.cancel(cx)))
        });
        let modes = self.instance_search().is_none().then(|| self.mode_tabs(cx));
        let sort = (self.mode == Mode::Search).then(|| self.render_sort(cx));
        h_flex()
            .gap_3()
            .children(cancel)
            .children(modes)
            .when(sort.is_some(), |row| row.child(toolbar_divider(cx)))
            .children(sort)
            .into_any_element()
    }

    fn mode_tabs(&self, cx: &Context<'_, Self>) -> QuietTabs {
        let selected = self
            .modes()
            .iter()
            .position(|mode| *mode == self.mode)
            .unwrap_or(0);
        let mut tabs = QuietTabs::segmented("catalog-mode");
        for mode in self.modes() {
            tabs = tabs.tab(None, tr(cx, mode.label()));
        }
        tabs.selected_index(selected)
            .on_change(cx.listener(Self::select_mode))
    }

    fn render_provider(&self, cx: &Context<'_, Self>) -> AnyElement {
        let selected = self.lookup_scope();
        let current = scope_label(selected, cx);
        let source = tr(cx, "discover.source");
        let scopes = SCOPES.map(|scope| self.supports_scope(scope));
        let select: Rc<IndexSelection> = Rc::new(cx.listener(Self::select_scope));
        quiet_dropdown(
            source_trigger("catalog-source", source_mark(selected), current, cx)
                .accessibility_label(format!("{source} · {current}")),
            Anchor::TopLeft,
            false,
            move |menu, _, cx| scope_menu(menu, selected, scopes, &select, cx),
        )
    }

    fn render_sort(&self, cx: &Context<'_, Self>) -> AnyElement {
        let current = sort_options()
            .find(|(sort, _)| *sort == self.order)
            .map_or("discover.sort.automatic", |(_, key)| key);
        let selected = self.order;
        let select: Rc<IndexSelection> = Rc::new(cx.listener(Self::select_sort));
        quiet_dropdown(
            filter_button("catalog-sort", DesignIcon::ArrowUpDown, cx)
                .label(tr(cx, current))
                .accessibility_label(format!(
                    "{} · {}",
                    tr(cx, "discover.sort.label"),
                    tr(cx, current)
                ))
                .dropdown_caret(true),
            Anchor::TopRight,
            false,
            move |menu, _, cx| sort_menu(menu, selected, &select, cx),
        )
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
                .label(summary)
                .accessibility_label(tr(cx, action))
                .tooltip(tr(cx, action))
                .on_click(
                    cx.listener(|view, _, window, cx| view.toggle_instance_filters(window, cx)),
                )
                .into_any_element(),
        )
    }

    fn input_label(&self) -> &'static str {
        match (self.mode, self.scope) {
            (Mode::Search, _) => "discover.search-terms",
            (Mode::Project, _) => "discover.project-key",
            (Mode::Match, SearchScope::Only(Provider::Modrinth)) => "discover.sha1",
            (Mode::Match, SearchScope::Only(Provider::CurseForge)) => "discover.fingerprint",
            (Mode::Match, _) => "discover.match-key",
        }
    }
}

fn source_mark(scope: SearchScope) -> CatalogMark {
    match scope {
        SearchScope::All => CatalogMark::Aggregate,
        SearchScope::Only(Provider::Modrinth) => CatalogMark::Modrinth,
        SearchScope::Only(Provider::CurseForge) => CatalogMark::CurseForge,
        SearchScope::Only(Provider::BbsMc) => CatalogMark::BbsMc,
    }
}

fn scope_menu(
    mut menu: QuietMenu,
    selected: SearchScope,
    scopes: [bool; SCOPES.len()],
    select: &Rc<IndexSelection>,
    cx: &App,
) -> QuietMenu {
    menu = menu.section(tr(cx, "discover.source"));
    for (index, scope) in SCOPES.into_iter().enumerate() {
        if !scopes[index] {
            continue;
        }
        let select = select.clone();
        let mark = source_mark(scope);
        let item = QuietMenuItem::new(scope_label(scope, cx))
            .artwork(move |cx| mark.render(cx))
            .checked(scope == selected);
        menu = menu.item(item.on_click(move |window, cx| select(&index, window, cx)));
    }
    menu
}

fn sort_menu(
    mut menu: QuietMenu,
    selected: SearchOrder,
    select: &Rc<IndexSelection>,
    cx: &App,
) -> QuietMenu {
    menu = menu.section(tr(cx, "discover.sort.label"));
    for (index, (sort, key)) in sort_options().enumerate() {
        let select = select.clone();
        let item = QuietMenuItem::new(tr(cx, key)).checked(sort == selected);
        menu = menu.item(item.on_click(move |window, cx| select(&index, window, cx)));
    }
    menu
}

impl Mode {
    fn label(self) -> &'static str {
        match self {
            Self::Search => "discover.search",
            Self::Project => "discover.project",
            Self::Match => "discover.match",
        }
    }
}
