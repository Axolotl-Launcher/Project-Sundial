// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::ContentIndexDebug;
use crate::i18n::tr;
use axlauncher_core::desktop::content::{ContentEntry, ResourceKind};
use axlauncher_ui::{App, AppContext, Context, Entity, InputEvent, InputState, Window};

pub(super) const PER_PAGE: usize = 50;

pub(super) struct Inventory {
    pub(super) input: Entity<InputState>,
    pub(super) kind: Option<ResourceKind>,
    pub(super) enabled: Option<bool>,
    pub(super) descending: bool,
    pub(super) page: usize,
}

impl ContentIndexDebug {
    pub(super) fn new_inventory(window: &mut Window, cx: &mut Context<'_, Self>) -> Inventory {
        let input =
            cx.new(|cx| InputState::new(window, cx).placeholder(tr(cx, "library.search-content")));
        cx.subscribe(&input, ContentIndexDebug::search_changed)
            .detach();
        Inventory {
            input,
            kind: Some(ResourceKind::Mod),
            enabled: None,
            descending: false,
            page: 0,
        }
    }
}
impl Inventory {
    pub(super) fn filtered(&self, entries: &[ContentEntry], cx: &App) -> Vec<usize> {
        let term = self.input.read(cx).value().trim().to_lowercase();
        let mut rows: Vec<_> = entries
            .iter()
            .enumerate()
            .filter(|(_, entry)| {
                self.kind.is_none_or(|kind| kind == entry.kind())
                    && self.enabled.is_none_or(|enabled| enabled == entry.enabled)
                    && entry.matches_search(&term)
            })
            .collect();
        rows.sort_by_cached_key(|(_, entry)| {
            entry
                .catalog_details()
                .project_name
                .unwrap_or(&entry.relative_path)
                .to_lowercase()
        });
        if self.descending {
            rows.reverse();
        }
        rows.into_iter().map(|(index, _)| index).collect()
    }
}

impl ContentIndexDebug {
    pub(in crate::panel::instances) fn select_kind(
        &mut self,
        kind: Option<ResourceKind>,
        cx: &mut Context<'_, Self>,
    ) {
        if kind == Some(ResourceKind::Schematic) {
            cx.emit(super::BrowseContent::Schematics);
            return;
        }
        self.inventory.kind = kind;
        self.inventory.enabled = None;
        self.reset_results(cx);
    }

    pub(in crate::panel::instances) fn review_mods(
        &mut self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.inventory.kind = Some(ResourceKind::Mod);
        self.inventory.enabled = None;
        self.inventory
            .input
            .update(cx, |input, cx| input.set_value("", window, cx));
        self.reset_results(cx);
    }

    fn search_changed(
        &mut self,
        _: Entity<InputState>,
        event: &InputEvent,
        cx: &mut Context<'_, Self>,
    ) {
        if matches!(event, InputEvent::Change) {
            self.reset_results(cx);
        }
    }

    pub(super) fn reset_results(&mut self, cx: &mut Context<'_, Self>) {
        self.inventory.page = 0;
        self.selected.clear();
        self.page_scroll.set_offset(axlauncher_ui::Point::default());
        cx.notify();
    }
}
