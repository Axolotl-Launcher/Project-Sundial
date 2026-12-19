// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! The title bar's tools and the pages they ask the shell to open.

use axlauncher_ui::{AnyElement, Context, IntoElement, Window};

use super::{Page, RootView};

impl RootView {
    pub(in crate::panel) fn add_account(
        &mut self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.accounts
            .update(cx, |view, cx| view.begin_adding(window, cx));
    }

    pub(in crate::panel) fn download_page_request(
        &mut self,
        _: &axlauncher_ui::Entity<crate::panel::downloads::DownloadsPanel>,
        request: &crate::panel::downloads::PageRequest,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let page = match request {
            crate::panel::downloads::PageRequest::Tasks => Page::Downloads,
            crate::panel::downloads::PageRequest::Limits => {
                self.navigation.settings = super::navigation::SettingsSection::Network;
                Page::Settings
            }
        };
        self.select_page(page, window, cx);
    }

    /// The download center, then the account capsule on every page but Home.
    pub(super) fn title_tools(&self, cx: &Context<'_, Self>) -> Vec<AnyElement> {
        let mut tools = vec![self.download_indicator.clone().into_any_element()];
        if self.page != Page::Home {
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
