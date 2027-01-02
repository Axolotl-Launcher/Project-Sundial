// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::{
    super::{Inspector, labels},
    Shown,
};
use crate::i18n::{language, tr};
use crate::seed_map::{items::Items, rows};
use axlauncher_core::desktop::seed_map::structure::loot::LootItem;
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, AnyElement, Context, DesignIcon, Icon, IconName, Label, QuietTabs, SurfaceLevels,
    Window, compact_select, div, h_flex, img, px, search_input, secondary_button,
    square_icon_button, v_flex,
};

const ICON_SIDE: f32 = 32.;

impl Inspector {
    pub(in crate::seed_map::details) fn loot_tab(&self, cx: &mut Context<'_, Self>) -> AnyElement {
        let Some(select) = self.loot.select.as_ref() else {
            return small("loot-no-loot", tr(cx, "seed-map.details.no-loot"));
        };
        let picker = compact_select(select, false, cx)
            .id("structure-container")
            .w_full();
        let row = h_flex()
            .gap_1()
            .flex_shrink_0()
            .child(div().min_w_0().flex_1().child(picker))
            .children(
                self.chosen_container(cx)
                    .and_then(|c| self.locator(0, c.id, cx)),
            )
            .children(self.copy_button(cx));
        let mut tab = v_flex().flex_1().min_h_0().gap_2().text_sm().child(row);
        if self.loot.busy {
            tab = tab
                .child(Label::new(tr(cx, "seed-map.details.loading")).id("structure-loot-loading"));
        }
        if let Some(error) = self.loot.error {
            tab = tab.child(
                Label::new(tr(cx, crate::seed_map::query_message(error)))
                    .id("structure-loot-error"),
            );
        }
        if self.loot.error == Some(super::QueryError::Unavailable) {
            tab = tab.child(
                secondary_button("structure-loot-retry", false, cx)
                    .label(tr(cx, "seed-map.details.retry"))
                    .on_click(cx.listener(|this, _, _, cx| this.load_loot(cx))),
            );
        }
        let Some(shown) = &self.loot.shown else {
            return tab.into_any_element();
        };
        let rows = rows::viewport(
            &self.loot.filter.scroll,
            cx.processor(|this, row, window, cx| this.inventory_row(row, window, cx)),
        );
        tab.children(self.filters(shown, cx))
            .child(rows)
            .into_any_element()
    }

    fn filters(&self, shown: &Shown, cx: &Context<'_, Self>) -> Option<AnyElement> {
        let filter = &self.loot.filter;
        if shown.sources.is_empty() {
            return None;
        }
        let field = search_input(filter.field.as_ref()?, false, false, cx)
            .id("structure-loot-search")
            .aria_label(tr(cx, "seed-map.details.loot-filter"))
            .cleanable(true)
            .w_full();
        let count = tr(cx, "seed-map.details.loot-count")
            .replace("{shown}", &filter.rows.len().to_string())
            .replace("{total}", &shown.sources.len().to_string());
        let rare = self.containers().any(|c| c.rare_archaeology());
        let select_rarity = cx.listener(|this, index: &usize, _, cx| {
            this.loot.filter.rare = *index == 1;
            this.filter_loot(cx);
        });
        let toggles = rare.then(|| {
            QuietTabs::segmented("structure-loot-rarity")
                .tab(None, tr(cx, "seed-map.rooms.all"))
                .tab(None, tr(cx, "seed-map.rooms.rare"))
                .selected_index(usize::from(filter.rare))
                .on_change(select_rarity)
        });
        let count = Label::new(count)
            .text_xs()
            .text_color(cx.theme().muted_foreground);
        Some(
            v_flex()
                .gap_1()
                .flex_shrink_0()
                .child(field)
                .child(h_flex().justify_between().children(toggles).child(count))
                .into_any_element(),
        )
    }

    fn inventory_row(
        &self,
        row: usize,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let (Some(shown), Some(layout)) = (&self.loot.shown, &self.layout) else {
            return div().into_any_element();
        };
        let mut wrapper = v_flex().w_full().pr_2().gap_2();
        if row == 0 {
            wrapper = wrapper.children(self.notices(shown, cx));
        }
        if let Some(&index) = self.loot.filter.rows.get(row) {
            let source = shown.sources.get(index).copied();
            let item = &shown.loot.items[index];
            return wrapper
                .child(self.loot_row(index, item, source, &self.items(cx), cx))
                .into_any_element();
        }
        wrapper
            .py_2()
            .child(self.actions(window, cx))
            .child(self.capabilities(layout, cx))
            .child(self.footer(&layout.insight, cx))
            .into_any_element()
    }

    fn notices(&self, shown: &Shown, cx: &Context<'_, Self>) -> Vec<AnyElement> {
        let muted = cx.theme().muted_foreground;
        let mut parts = Vec::new();
        if shown.loot.estimated {
            let note = Label::new(tr(cx, "seed-map.details.estimated-loot"));
            parts.push(note.text_xs().text_color(muted).into_any_element());
        }
        if !shown.loot.supported {
            parts.push(small("loot-no-loot", tr(cx, "seed-map.details.no-loot")));
        }
        if shown.loot.truncated {
            parts.push(small(
                "loot-truncated",
                tr(cx, "seed-map.details.loot-truncated"),
            ));
        }
        if !shown.loot.unresolved_tables.is_empty() {
            let tables = shown.loot.unresolved_tables.iter();
            let tables = tables
                .enumerate()
                .map(|(index, table)| unresolved_note(index, table, cx));
            let heading = Label::new(tr(cx, "seed-map.details.unresolved"));
            parts.push(
                v_flex()
                    .child(heading)
                    .children(tables.collect::<Vec<_>>())
                    .into_any_element(),
            );
        }
        if !shown.loot.supported || !self.loot.filter.rows.is_empty() {
            return parts;
        }
        let key = if shown.loot.items.is_empty() {
            "seed-map.details.loot-empty"
        } else {
            "seed-map.details.loot-no-matches"
        };
        parts.push(small(format!("loot-note:{key}"), tr(cx, key)));
        parts
    }

    fn copy_button(&self, cx: &Context<'_, Self>) -> Option<AnyElement> {
        let shown = self.loot.shown.as_ref()?;
        let visible = self.loot.filter.rows.len();
        if !shown.loot.supported || visible == 0 {
            return None;
        }
        let icon: Icon = if self.loot.copied {
            IconName::Check.into()
        } else {
            DesignIcon::ClipboardCopy.into()
        };
        let key = if self.loot.copied {
            "seed-map.details.copied"
        } else if shown.loot.items.len() != visible {
            "seed-map.details.loot-copy-matches"
        } else {
            "seed-map.details.copy"
        };
        Some(
            square_icon_button(
                "structure-copy-loot",
                icon,
                tr(cx, key),
                self.loot.copied,
                cx,
            )
            .on_click(cx.listener(|this, _, _, cx| this.copy_loot(cx)))
            .into_any_element(),
        )
    }

    fn locator(&self, index: usize, id: u32, cx: &Context<'_, Self>) -> Option<AnyElement> {
        if self.layout.as_ref()?.parts.is_empty() {
            return None;
        }
        Some(
            square_icon_button(
                ("structure-locate-loot", index),
                DesignIcon::Compass,
                tr(cx, "seed-map.details.loot-locate"),
                self.orbit.tracked == Some(id),
                cx,
            )
            .on_click(cx.listener(move |this, _, window, cx| this.locate_loot(id, window, cx)))
            .into_any_element(),
        )
    }

    fn loot_row(
        &self,
        index: usize,
        item: &LootItem,
        source: Option<u32>,
        items: &Items,
        cx: &Context<'_, Self>,
    ) -> AnyElement {
        let muted = cx.theme().muted_foreground;
        let lang = language(cx);
        let name = items.name(&item.id, lang);
        let name = if name.is_empty() {
            tr(cx, "seed-map.names.unknown-item").to_owned()
        } else {
            name
        };
        let notes = labels::loot_notes(item, items, cx)
            .into_iter()
            .enumerate()
            .map(|(slot, note)| {
                Label::new(note)
                    .id(format!("loot-note-{index}-{slot}"))
                    .text_xs()
                    .text_color(muted)
                    .into_any_element()
            });
        let locator = source.and_then(|id| self.locator(index, id, cx));
        let source = source
            .and_then(|id| self.containers().find(|c| c.id == id))
            .map(|container| {
                let text = tr(cx, "seed-map.details.loot-source")
                    .replace("{container}", &self.container_label(container, cx));
                Label::new(text)
                    .text_xs()
                    .text_color(muted)
                    .into_any_element()
            });
        h_flex()
            .id(("structure-loot", index))
            .items_start()
            .gap_2()
            .py_2()
            .border_b_1()
            .border_color(SurfaceLevels::current(cx).border)
            .when_some(items.icon(&item.id), |row, icon| {
                row.child(img(icon).size(px(ICON_SIDE)).flex_shrink_0())
            })
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(
                        Label::new(format!("{name} ×{}", item.count))
                            .font_weight(axlauncher_ui::FontWeight::BOLD),
                    )
                    .children(notes.collect::<Vec<_>>())
                    .children(source),
            )
            .children(locator)
            .into_any_element()
    }
}

fn unresolved_note(index: usize, table: &str, cx: &Context<'_, Inspector>) -> AnyElement {
    small(format!("loot-unresolved-{index}"), labels::table(table, cx))
}

pub(super) fn small(id: impl Into<axlauncher_ui::ElementId>, text: &str) -> AnyElement {
    Label::new(text.to_owned())
        .id(id)
        .text_xs()
        .into_any_element()
}
