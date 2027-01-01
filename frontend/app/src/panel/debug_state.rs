// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_ui::{Context, Entity};

use super::{RootView, java, shell};

impl RootView {
    pub(super) fn debug_page_is_open(&self) -> bool {
        self.page == shell::Page::Debug
    }

    pub(super) fn java_changed(
        &mut self,
        _: Entity<java::JavaPanel>,
        event: &java::JavaEvent,
        cx: &mut Context<'_, Self>,
    ) {
        match event {
            java::JavaEvent::RefreshStarted => self.debug.inspection.mark_java_refresh(),
            java::JavaEvent::CatalogChanged => self.debug.inspection.invalidate_refreshed_catalog(),
            java::JavaEvent::CatalogWritten => self.invalidate_inspection(),
        }
        cx.notify();
    }
}
