// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::{App, Browser, BrowserItem, Context, Div, Entity, RootView, Window};
use crate::i18n::{interpolate, tr};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ClipboardItem, ConfirmationKind, DesignIcon, Disableable, KeyDownEvent, Modifiers,
    NotificationType, PathPromptOptions, PopupMenu, PopupMenuItem, WeakEntity, WindowExt, h_flex,
    library, open_quiet_confirmation, quiet_toast,
};
use std::{collections::BTreeSet, path::PathBuf};

fn lines(values: impl Iterator<Item = impl AsRef<str>>) -> String {
    let mut text = String::new();
    for value in values {
        if !text.is_empty() {
            text.push('\n');
        }
        text.push_str(value.as_ref());
    }
    text
}

#[derive(Default)]
pub(super) struct Selection {
    rows: BTreeSet<usize>,
    anchor: Option<usize>,
}

impl Selection {
    pub(super) fn contains(&self, index: usize) -> bool {
        self.rows.contains(&index)
    }

    fn len(&self) -> usize {
        self.rows.len()
    }

    fn items(&self, entries: &[BrowserItem]) -> Vec<BrowserItem> {
        self.rows
            .iter()
            .filter_map(|i| entries.get(*i).cloned())
            .collect()
    }

    fn select_all(&mut self, visible: &[usize]) {
        self.rows.extend(visible);
    }

    pub(super) fn click(&mut self, index: usize, visible: &[usize], modifiers: Modifiers) {
        let additive = modifiers.control || modifiers.platform;
        if !additive {
            self.rows.clear();
        }
        if modifiers.shift
            && let Some(anchor) = self.anchor
        {
            let range = anchor.min(index)..=anchor.max(index);
            self.rows
                .extend(visible.iter().filter(|row| range.contains(row)));
            return;
        }
        self.toggle(index);
    }

    pub(super) fn toggle(&mut self, index: usize) {
        self.anchor = Some(index);
        if !self.rows.insert(index) {
            self.rows.remove(&index);
        }
    }
}

#[derive(Clone, Copy)]
enum Action {
    Copy,
    Paths,
    Delete,
}

pub(super) enum FileRequest {
    Import(Vec<PathBuf>),
    Edit {
        items: Vec<BrowserItem>,
        destination: Option<PathBuf>,
    },
}

impl Browser {
    pub(super) fn file_actions(&self, cx: &Context<'_, Self>) -> Option<Div> {
        if !self.origin.supports_file_actions() || self.selection.len() == 0 {
            return None;
        }
        let count = interpolate(
            tr(cx, "browser.selected"),
            &[("count", &self.selection.len().to_string())],
        );
        let mut buttons = h_flex().gap_1().child(count);
        for (id, icon, label, action) in [
            (
                "browser-copy",
                DesignIcon::Copy,
                "browser.copy-to",
                Action::Copy,
            ),
            (
                "browser-delete",
                DesignIcon::Trash,
                "content-index.delete-selected",
                Action::Delete,
            ),
        ] {
            buttons = buttons.child(
                library::icon_button(id, icon, tr(cx, label), cx)
                    .debug_selector(move || id.into())
                    .disabled(self.busy || !self.editable)
                    .on_click(
                        cx.listener(move |view, _, window, cx| view.perform(action, window, cx)),
                    ),
            );
        }
        Some(buttons)
    }

    pub(super) fn file_shortcut(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> bool {
        if !self.origin.supports_file_actions()
            || !self.focus.is_focused(window)
            || window.has_active_dialog(cx)
        {
            return false;
        }
        let modifiers = event.keystroke.modifiers;
        let ctrl = modifiers.control || modifiers.platform;
        match event.keystroke.key.as_str() {
            "a" if ctrl => self.selection.select_all(&self.visible),
            "c" if ctrl => self.perform(Action::Paths, window, cx),
            "delete" if !event.is_held => self.perform(Action::Delete, window, cx),
            "escape" => self.selection = Selection::default(),
            _ => return false,
        }
        cx.notify();
        true
    }

    fn perform(&self, action: Action, window: &mut Window, cx: &mut Context<'_, Self>) {
        if !self.editable || self.busy || self.selection.len() == 0 {
            return;
        }
        let items = self.selection.items(&self.items);
        match action {
            Action::Copy => Self::copy_to(items, window, cx),
            Action::Delete => Self::confirm_delete(items, window, cx),
            Action::Paths => {
                let paths = lines(items.iter().map(|item| item.path().display().to_string()));
                cx.write_to_clipboard(ClipboardItem::new_string(paths));
            }
        }
    }

    fn copy_to(items: Vec<BrowserItem>, window: &mut Window, cx: &mut Context<'_, Self>) {
        let picker = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: None,
        });
        cx.spawn_in(window, async move |view, cx| {
            let paths = match picker.await {
                Ok(Ok(Some(paths))) => paths,
                Ok(Ok(None)) | Err(_) => return,
                Ok(Err(error)) => return Self::report_folder_error(cx, &error.to_string()),
            };
            Self::request_copy(&view, items, paths, cx);
        })
        .detach();
    }

    fn confirm_delete(items: Vec<BrowserItem>, window: &mut Window, cx: &mut Context<'_, Self>) {
        let title = interpolate(
            tr(cx, "browser.confirm-delete"),
            &[("count", &items.len().to_string())],
        );
        let description = lines(items.iter().take(4).map(BrowserItem::name));
        let owner = cx.weak_entity();
        let actions = (
            tr(cx, "content-index.cancel"),
            tr(cx, "content-index.delete"),
        );
        open_quiet_confirmation(
            window,
            cx,
            ConfirmationKind::Destructive,
            title,
            description,
            actions,
            move |_, cx| Self::request_files(&owner, items.clone(), None, cx),
        );
    }
}

impl RootView {
    pub(super) fn subscribe_files(
        browser: &Entity<Browser>,
        window: &Window,
        cx: &mut Context<'_, Self>,
    ) {
        cx.subscribe_in(browser, window, Self::handle_files)
            .detach();
    }

    fn handle_files(
        &mut self,
        panel: &Entity<Browser>,
        request: &FileRequest,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let Some(entry) = self
            .content_instance()
            .and_then(|id| self.content_instance_entry(id))
        else {
            return;
        };
        if self.active_browser(entry, cx) != Some(panel) {
            return;
        }
        let Some(data) = self.paths.clone() else {
            return;
        };
        if self.instance_files_busy(entry.location().directory()) {
            self.show_operation_error(tr(cx, "browser.busy").to_owned());
            cx.notify();
            return;
        }
        if !panel.update(cx, Browser::begin_edit) {
            return;
        }
        let reply = match request {
            FileRequest::Import(paths) => {
                axlauncher_core::desktop::instance_queries::import_schematics(
                    &self.events,
                    data,
                    entry.clone(),
                    paths.clone(),
                )
            }
            FileRequest::Edit {
                items,
                destination: Some(folder),
            } => BrowserItem::copy_to(
                items.clone(),
                entry.clone(),
                &self.events,
                data,
                folder.clone(),
            ),
            FileRequest::Edit {
                items,
                destination: None,
            } => BrowserItem::recycle(items.clone(), entry.clone(), &self.events, data),
        };

        let panel = panel.downgrade();
        cx.spawn_in(window, async move |_, cx| {
            let result = reply.await;
            cx.update(|w, cx| finish_files(&panel, result.map_err(|e| e.to_string()), w, cx))
                .unwrap_or_else(|error| tracing::debug!(%error, "Instance window closed"));
        })
        .detach();
    }
}

impl Browser {
    fn begin_edit(&mut self, cx: &mut Context<'_, Self>) -> bool {
        if !self.editable || self.busy {
            return false;
        }
        self.busy = true;
        cx.notify();
        true
    }

    fn finish_edit(&mut self, cx: &mut Context<'_, Self>) {
        self.busy = false;
        self.refresh(cx);
    }

    pub(super) fn file_menu(
        mut menu: PopupMenu,
        panel: &WeakEntity<Browser>,
        index: usize,
        disabled: bool,
        cx: &mut App,
    ) -> PopupMenu {
        let Some(view) = panel.upgrade() else {
            return menu;
        };
        view.update(cx, |view, cx| view.select_context_row(index, cx));
        for (label, action) in [
            ("browser.copy-to", Action::Copy),
            ("browser.copy-path", Action::Paths),
            ("content-index.delete", Action::Delete),
        ] {
            menu = menu.item(Self::file_action(
                panel.clone(),
                tr(cx, label),
                action,
                disabled,
            ));
        }
        menu
    }

    fn select_context_row(&mut self, index: usize, cx: &mut Context<'_, Self>) {
        if !self.selection.contains(index) {
            self.selection
                .click(index, &self.visible, Modifiers::default());
            cx.notify();
        }
    }

    fn file_action(
        owner: WeakEntity<Browser>,
        label: &'static str,
        action: Action,
        disabled: bool,
    ) -> PopupMenuItem {
        PopupMenuItem::new(label)
            .disabled(disabled)
            .on_click(move |_, w, cx| {
                owner
                    .update(cx, |view, cx| view.perform(action, w, cx))
                    .unwrap_or_else(|error| tracing::debug!(%error,"File browser closed"));
            })
    }

    fn request_copy(
        view: &WeakEntity<Browser>,
        items: Vec<BrowserItem>,
        paths: Vec<PathBuf>,
        cx: &mut axlauncher_ui::AsyncWindowContext,
    ) {
        if let Some(folder) = paths.into_iter().next() {
            Self::request_files(view, items, Some(folder), cx);
        }
    }

    fn request_files<C: axlauncher_ui::AppContext>(
        view: &WeakEntity<Browser>,
        items: Vec<BrowserItem>,
        destination: Option<PathBuf>,
        cx: &mut C,
    ) {
        let request = FileRequest::Edit { items, destination };
        view.update(cx, |_, cx| cx.emit(request))
            .unwrap_or_else(|error| tracing::debug!(%error, "Source closed"));
    }
}

fn finish_files(
    panel: &WeakEntity<Browser>,
    result: Result<(), String>,
    w: &mut Window,
    cx: &mut App,
) {
    if let Some(panel) = panel.upgrade() {
        panel.update(cx, Browser::finish_edit);
    }
    let (kind, message) = match result {
        Ok(()) => (NotificationType::Success, tr(cx, "browser.done").to_owned()),
        Err(error) => (NotificationType::Error, error),
    };
    w.push_notification(quiet_toast(kind, message, cx), cx);
}

#[cfg(test)]
#[path = "../../../../../../../tests/frontend/app/src/panel/instances/library/browser/files.rs"]
mod tests;
