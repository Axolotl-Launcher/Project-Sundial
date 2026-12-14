// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_ui::{App, Context, Window};

use super::{Discover, Provider, SearchScope, provider_label, tr};

pub(super) const SCOPES: [SearchScope; 4] = [
    SearchScope::All,
    SearchScope::Only(Provider::Modrinth),
    SearchScope::Only(Provider::CurseForge),
    SearchScope::Only(Provider::BbsMc),
];

impl Discover {
    pub(super) fn select_scope(
        &mut self,
        index: &usize,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let Some(&scope) = SCOPES
            .get(*index)
            .filter(|&&scope| scope != self.scope && self.supports_scope(scope))
        else {
            return;
        };
        self.set_scope(scope, window, cx);
        self.clear_results(cx);
        self.submit(window, cx);
    }

    pub(super) fn supports_scope(&self, scope: SearchScope) -> bool {
        self.instance_search().is_none() || scope != SearchScope::Only(Provider::BbsMc)
    }
}

pub(super) fn scope_label(scope: SearchScope, cx: &App) -> &'static str {
    match scope {
        SearchScope::All => tr(cx, "discover.source.all"),
        SearchScope::Only(provider) => provider_label(provider),
    }
}
