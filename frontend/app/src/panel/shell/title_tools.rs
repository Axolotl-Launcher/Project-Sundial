// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! The title bar's tools and the pages they ask the shell to open.

use axlauncher_ui::{AnyElement, Context, IntoElement, Window};

use super::{Page, RootView};

impl RootView {
    /// The download center, then the account capsule outside Home and its reader.
    pub(super) fn title_tools(&self, cx: &Context<'_, Self>) -> Vec<AnyElement> {
        let mut tools = vec![self.download_indicator.clone().into_any_element()];
        if !self.home_page_is_open() {
            let current = self.page == Page::Accounts;
            tools.extend(crate::panel::accounts::account_capsule(
                &self.accounts,
                current,
                cx,
            ));
        }
        tools
    }

    pub(in crate::panel) fn open_account_center(
        &mut self,
        _: &axlauncher_ui::Entity<crate::panel::accounts::AccountsPanel>,
        _: &crate::panel::accounts::OpenAccountCenter,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.select_page(Page::Accounts, window, cx);
    }
}
