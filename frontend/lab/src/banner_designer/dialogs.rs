// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Dialog entry points and the shared dialog lifecycle helpers.

mod base_color;
mod create;
mod export;
mod import;
mod layer_editor;
mod replace_color;

use super::BannerDesigner;
use crate::i18n::tr;
use axlauncher_ui::{
    App, Button, Context, FocusHandle, WeakEntity, Window, WindowExt, secondary_button,
};

impl BannerDesigner {
    /// Drops transient dialog inputs and image cache once a dialog closes.
    pub(super) fn dialog_closed(&mut self, cx: &mut Context<'_, Self>) {
        if self.dialog.is_none() {
            return;
        }
        self.dialog = None;
        self.import_request += 1;
        self.images.clear(cx);
        cx.notify();
    }

    fn reset_dialog(&mut self, cx: &mut Context<'_, Self>) -> FocusHandle {
        self.dialog = None;
        self.import_request += 1;
        self.images.clear(cx);
        cx.notify();
        self.focus.clone()
    }

    /// Forwards dialog dismissal to the editor entity behind a weak handle.
    pub(crate) fn close_dialog_view(view: &WeakEntity<Self>, cx: &mut App) {
        if let Some(entity) = view.upgrade() {
            entity.update(cx, |this, cx| this.dialog_closed(cx));
        }
    }

    /// Applies `action`, then closes the dialog window and restores editor focus.
    pub(crate) fn close_after(
        view: &WeakEntity<Self>,
        window: &mut Window,
        cx: &mut App,
        action: impl FnOnce(&mut Self, &mut Context<'_, Self>),
    ) {
        let Some(entity) = view.upgrade() else {
            window.close_dialog(cx);
            return;
        };
        let focus = entity.update(cx, |this, cx| {
            action(this, cx);
            this.reset_dialog(cx)
        });
        window.close_dialog(cx);
        window.focus(&focus, cx);
    }

    /// A quiet cancel or close button wired to reset the dialog state.
    pub(crate) fn cancel_button(
        id: &'static str,
        key: &'static str,
        view: WeakEntity<Self>,
        cx: &App,
    ) -> Button {
        secondary_button(id, false, cx)
            .label(tr(cx, key))
            .on_click(move |_, window, cx| BannerDesigner::cancel_dialog(&view, window, cx))
    }

    fn cancel_dialog(view: &WeakEntity<Self>, window: &mut Window, cx: &mut App) {
        let Some(entity) = view.upgrade() else {
            window.close_dialog(cx);
            return;
        };
        let focus = entity.update(cx, |this, cx| this.reset_dialog(cx));
        window.close_dialog(cx);
        window.focus(&focus, cx);
    }
}
