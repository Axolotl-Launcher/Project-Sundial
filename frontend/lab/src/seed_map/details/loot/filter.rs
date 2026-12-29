// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Search the existing predictions without rolling the inventories again.

use super::{Inspector, Loot, LootItem, Shown, labels};
use crate::i18n::{language, tr};
use crate::seed_map::{details::parts, items::Items};
use axlauncher_ui::{App, AppContext, Context, Entity, InputEvent, InputState, ListState, Window};
use std::{borrow::Cow, collections::HashSet};

pub(super) struct Filter {
    pub field: Option<Entity<InputState>>,
    pub rare: bool,
    pub rows: Vec<usize>,
    pub scroll: ListState,
}

impl Default for Filter {
    fn default() -> Self {
        Self {
            field: None,
            rare: false,
            rows: Vec::new(),
            scroll: parts::scroll(),
        }
    }
}

/// Callers normalize the query once per search, including area searches.
pub(in crate::seed_map) fn matches_item(
    item: &LootItem,
    query: &str,
    items: &Items,
    cx: &App,
) -> bool {
    let matches = |value: &str| value.to_lowercase().contains(query);
    let id = |value: &str| {
        value
            .to_lowercase()
            .contains(query.trim_start_matches("minecraft:"))
    };
    query.is_empty()
        || id(&item.id)
        || matches(&items.name(&item.id, language(cx)))
        || item.enchantments.iter().any(|entry| id(&entry.id))
        || item.effect.as_deref().is_some_and(id)
        || labels::loot_notes(item, items, cx)
            .iter()
            .any(|note| matches(note))
}

impl Shown {
    pub(super) fn visible_loot(&self, visible: &[usize]) -> Cow<'_, Loot> {
        if self.loot.items.len() == visible.len() {
            return Cow::Borrowed(&self.loot);
        }
        let mut result = self.loot.clone();
        result.items = visible
            .iter()
            .map(|&i| self.loot.items[i].clone())
            .collect();
        Cow::Owned(result)
    }

    fn visible_rows(
        &self,
        rare: Option<&HashSet<u32>>,
        query: &str,
        catalog: &Items,
        cx: &App,
    ) -> Vec<usize> {
        if self.sources.is_empty() {
            return (0..self.loot.items.len()).collect();
        }
        self.loot
            .items
            .iter()
            .enumerate()
            .filter(|(i, _)| rare.is_none_or(|set| set.contains(&self.sources[*i])))
            .filter(|(_, item)| matches_item(item, query, catalog, cx))
            .map(|(i, _)| i)
            .collect()
    }
}

impl Inspector {
    pub(super) fn install_loot_filter(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let label = tr(cx, "seed-map.details.loot-filter");
        let field = cx.new(|cx| InputState::new(window, cx).placeholder(label));
        cx.subscribe(&field, Self::loot_query_changed).detach();
        cx.observe(&self.inputs.items, |this, _, cx| this.filter_loot(cx))
            .detach();
        self.loot.filter.field = Some(field);
    }

    fn loot_query_changed(
        &mut self,
        _: Entity<InputState>,
        event: &InputEvent,
        cx: &mut Context<'_, Self>,
    ) {
        if matches!(event, InputEvent::Change) {
            self.filter_loot(cx);
        }
    }

    pub(super) fn refresh_loot_filter(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if let Some(field) = &self.loot.filter.field {
            let label = tr(cx, "seed-map.details.loot-filter");
            field.update(cx, |input, cx| input.set_placeholder(label, window, cx));
        }
        self.filter_loot(cx);
    }

    pub(super) fn filter_loot(&mut self, cx: &mut Context<'_, Self>) {
        let Some(shown) = &self.loot.shown else {
            return;
        };
        let query = self
            .loot
            .filter
            .field
            .as_ref()
            .map(|field| field.read(cx).value().trim().to_lowercase())
            .unwrap_or_default();
        let rare = self.loot.filter.rare.then(|| {
            self.containers()
                .filter(|c| c.rare_archaeology())
                .map(|c| c.id)
                .collect()
        });
        self.loot.filter.rows = shown.visible_rows(rare.as_ref(), &query, &self.items(cx), cx);
        // Keep a final row for actions, capabilities and the technical footer.
        self.loot
            .filter
            .scroll
            .reset(self.loot.filter.rows.len() + 1);
        self.loot.copied = false;
        cx.notify();
    }
}
