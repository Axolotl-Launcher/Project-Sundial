// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, AnyElement, App, Button, ButtonVariants, CatalogMark, CheckboxState, Context,
    DesignIcon, Icon, IntoElement, SurfaceLevels, Window, control_shadow, div, h_flex, px,
    quiet_popover, quiet_row_checkbox, v_flex,
};

use super::presentation::{CAPTION_TEXT, CONTROL_HEIGHT, CONTROL_TEXT, SEARCH_HEIGHT};
use super::{Discover, Provider, SearchScope, provider_label, tr};

impl Discover {
    pub(super) fn render_provider(
        &self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let title = tr(cx, "discover.source");
        let label = format!("{title} · {}", scope_label(self.scope, cx));
        let trigger = Button::new("catalog-source")
            .ghost()
            .w(px(88.))
            .h(SEARCH_HEIGHT)
            .p_0()
            .rounded_full()
            .bg(SurfaceLevels::current(cx).card)
            .shadow(control_shadow(cx))
            .accessibility_label(label.clone())
            .tooltip(label)
            .child(source_icon(self.scope, cx));
        let menu = v_flex()
            .w(px(208.))
            .child(
                div()
                    .px_2()
                    .py_1()
                    .text_size(CAPTION_TEXT)
                    .text_color(cx.theme().muted_foreground)
                    .child(title),
            )
            .child(self.provider_row(Provider::Modrinth, window, cx))
            .child(self.provider_row(Provider::CurseForge, window, cx))
            .when(self.instance_search().is_none(), |menu| {
                menu.child(div().h_px().my_1().bg(cx.theme().border))
                    .child(self.provider_row(Provider::BbsMc, window, cx))
            })
            .child(
                div()
                    .mt_1()
                    .p_2()
                    .rounded(px(8.))
                    .bg(cx.theme().muted)
                    .text_size(CAPTION_TEXT)
                    .text_color(cx.theme().muted_foreground)
                    .child(tr(cx, "discover.source.hint")),
            );
        quiet_popover("discover-sources", trigger, false, cx, menu)
    }

    fn provider_row(
        &self,
        provider: Provider,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let checked = match self.scope {
            SearchScope::Only(current) => current == provider,
            SearchScope::Primary => provider != Provider::BbsMc,
            SearchScope::All => true,
        };
        let state = if checked {
            CheckboxState::Checked
        } else {
            CheckboxState::Unchecked
        };
        let label = provider_label(provider);
        let change = cx.listener(move |view, _: &CheckboxState, window, cx| {
            view.toggle_provider(provider, window, cx);
        });
        let disabled = self.scope == SearchScope::Only(provider) && provider != Provider::BbsMc;
        let hover = cx.theme().muted;
        quiet_row_checkbox(
            format!("discover-source-{label}"),
            label,
            state,
            disabled,
            window,
            cx,
        )
        .w_full()
        .h(CONTROL_HEIGHT)
        .px_2()
        .rounded(px(8.))
        .hover(move |row| row.bg(hover))
        .child(source_mark(provider).render(cx))
        .child(div().text_size(CONTROL_TEXT).child(label))
        .on_change(move |next, _, window, cx| change(&next, window, cx))
        .into_any_element()
    }

    fn toggle_provider(
        &mut self,
        provider: Provider,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if provider == Provider::BbsMc && self.instance_search().is_some() {
            return;
        }
        let scope = toggled_scope(self.scope, provider);
        if scope == self.scope {
            return;
        }
        self.set_scope(scope, window, cx);
        self.clear_results(cx);
        self.submit(window, cx);
    }
}

pub(super) fn toggled_scope(current: SearchScope, provider: Provider) -> SearchScope {
    use Provider::{BbsMc, CurseForge, Modrinth};
    use SearchScope::{All, Only, Primary};
    match (current, provider) {
        (Primary | All, Modrinth) => Only(CurseForge),
        (Primary | All, CurseForge) => Only(Modrinth),
        (Only(BbsMc) | All, BbsMc) => Primary,
        (Only(BbsMc), _) | (_, BbsMc) => Only(provider),
        (Only(single), other) if single != other => Primary,
        _ => current,
    }
}

fn source_mark(provider: Provider) -> CatalogMark {
    match provider {
        Provider::Modrinth => CatalogMark::Modrinth,
        Provider::CurseForge => CatalogMark::CurseForge,
        Provider::BbsMc => CatalogMark::BbsMc,
    }
}

fn source_icon(scope: SearchScope, cx: &App) -> impl IntoElement + use<> {
    let mark = match scope {
        SearchScope::All | SearchScope::Primary => CatalogMark::Aggregate,
        SearchScope::Only(provider) => source_mark(provider),
    };
    h_flex().gap_1().child(mark.render(cx)).child(
        Icon::new(DesignIcon::ChevronDown)
            .size_4()
            .text_color(cx.theme().muted_foreground),
    )
}

pub(super) fn scope_label(scope: SearchScope, cx: &App) -> &'static str {
    match scope {
        SearchScope::Primary | SearchScope::All => tr(cx, "discover.source.all"),
        SearchScope::Only(provider) => provider_label(provider),
    }
}
