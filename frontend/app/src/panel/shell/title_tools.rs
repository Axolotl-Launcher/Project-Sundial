// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_ui::{AnyElement, Context, IntoElement, NavigationFrame, Window};

use super::{Page, RootView};

impl RootView {
    pub(super) fn title_tools(
        &self,
        frame: NavigationFrame,
        cx: &Context<'_, Self>,
    ) -> Vec<AnyElement> {
        let mut tools = vec![self.download_indicator.clone().into_any_element()];
        tools.extend(frame.account_control(|| {
            crate::panel::accounts::account_capsule(
                &self.accounts,
                self.page == Page::Accounts,
                frame,
                cx,
            )
        }));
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
