// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::super::super::filters;
use super::super::{BrowseContent, ContentIndexDebug};
use crate::i18n::{interpolate, tr};
use axlauncher_core::desktop::content::{RefreshMode, ResourceKind};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, Anchor, AnyElement, CheckboxState, Context, DesignIcon, Disableable, Div,
    QuietMenuItem, Window, div, h_flex,
    library::{self, Tone, button},
    px, quiet_dropdown, quiet_row_checkbox,
};

impl ContentIndexDebug {
    pub(super) fn inventory_tools(&self, cx: &Context<'_, Self>) -> Div {
        let kinds = [
            (Some(ResourceKind::Mod), "library.mods"),
            (
                Some(ResourceKind::ResourcePack),
                "discover.kind.resource-pack",
            ),
            (Some(ResourceKind::ShaderPack), "discover.kind.shader"),
            (Some(ResourceKind::DataPack), "discover.kind.data-pack"),
            (None, "library.all"),
        ]
        .map(|(kind, key)| (kind, tr(cx, key).to_owned()))
        .to_vec();
        let kind = filters::menu(
            "inventory-kind",
            DesignIcon::Puzzle,
            self.inventory.kind,
            kinds,
            cx.listener(|panel, kind, _, cx| {
                panel.inventory.kind = *kind;
                panel.inventory.enabled = None;
                panel.reset_results(cx);
            }),
            cx,
        );
        let count = self.eligible_upgrades(false).count();
        let update = button("content-index-upgrade-all", Tone::Subtle, cx)
            .icon(DesignIcon::RefreshCw)
            .debug_selector(|| "content-index-upgrade-all".into())
            .label(interpolate(
                tr(cx, "library.update-count"),
                &[("count", &count.to_string())],
            ))
            .disabled(self.mutation_disabled() || count == 0)
            .on_click(cx.listener(|panel, _, window, cx| panel.confirm_upgrade(false, window, cx)));
        let add = button("content-index-browse", Tone::Strong, cx)
            .icon(DesignIcon::Plus)
            .debug_selector(|| "content-index-browse".into())
            .label(tr(cx, "library.add"))
            .disabled(self.instance.is_none())
            .on_click(cx.listener(|_, _, _, cx| cx.emit(BrowseContent)));
        library::tools(cx)
            .debug_selector(|| "content-index-toolbar".into())
            .child(kind)
            .child(filters::search(
                &self.inventory.input,
                "library.search-content",
                cx,
            ))
            .when(
                self.inventory
                    .kind
                    .is_none_or(|kind| kind == ResourceKind::Mod),
                |row| row.child(update),
            )
            .child(add)
    }

    pub(super) fn inventory_summary(
        &self,
        indices: &[usize],
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Div {
        let modes = self.enabled_filter(cx);
        let sorts = [(false, "library.asc"), (true, "library.desc")]
            .map(|(key, label)| (key, tr(cx, label).to_owned()))
            .to_vec();
        let sort = filters::menu(
            "inventory-sort",
            DesignIcon::ArrowUpDown,
            self.inventory.descending,
            sorts,
            cx.listener(|panel, desc, _, cx| {
                panel.inventory.descending = *desc;
                panel.reset_results(cx);
            }),
            cx,
        );
        let msg = if self.inventory.kind == Some(ResourceKind::Mod) {
            "library.mod-count"
        } else {
            "library.file-count"
        };
        let count = interpolate(tr(cx, msg), &[("count", &indices.len().to_string())]);
        h_flex()
            .debug_selector(|| "content-index-header".into())
            .gap_2()
            .w_full()
            .flex_shrink_0()
            .children(self.filtered_checkbox(indices, window, cx))
            .child(
                div()
                    .debug_selector(|| "content-index-status".into())
                    .min_w_0()
                    .truncate()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child(count),
            )
            .child(self.refresh_menu(cx))
            .child(div().flex_1())
            .when(
                self.inventory
                    .kind
                    .is_none_or(|kind| kind == ResourceKind::Mod),
                |v| v.child(modes),
            )
            .child(sort)
    }

    fn enabled_filter(&self, cx: &Context<'_, Self>) -> Div {
        let mut modes = library::track(cx);
        for (enabled, key) in [
            (None, "library.all"),
            (Some(true), "library.enabled"),
            (Some(false), "library.disabled"),
        ] {
            modes = modes.child(
                library::choice(key, self.inventory.enabled == enabled, cx)
                    .debug_selector(move || key.into())
                    .label(tr(cx, key))
                    .on_click(
                        cx.listener(move |panel, _, _, cx| panel.filter_enabled(enabled, cx)),
                    ),
            );
        }
        modes
    }

    fn filter_enabled(&mut self, enabled: Option<bool>, cx: &mut Context<'_, Self>) {
        self.inventory.enabled = enabled;
        self.reset_results(cx);
    }

    fn filtered_checkbox(
        &self,
        indices: &[usize],
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Option<AnyElement> {
        let paths: Vec<_> = indices
            .iter()
            .filter_map(|i| self.entries.get(*i))
            .filter(|e| e.kind() == ResourceKind::Mod)
            .map(|e| e.relative_path.clone())
            .collect();
        if paths.is_empty() {
            return None;
        }
        let state = if self.selected.is_empty() {
            CheckboxState::Unchecked
        } else if paths.iter().all(|path| self.selected.contains(path)) {
            CheckboxState::Checked
        } else {
            CheckboxState::Indeterminate
        };
        let change = cx.listener(move |panel, state: &CheckboxState, _, cx| {
            panel
                .selected
                .replace(&paths, *state == CheckboxState::Checked);
            cx.notify();
        });
        Some(
            quiet_row_checkbox(
                "content-index-select-all",
                tr(cx, "content-index.select-all"),
                state,
                false,
                window,
                cx,
            )
            .on_change(move |state, _, window, cx| change(&state, window, cx))
            .into_any_element(),
        )
    }

    fn refresh_menu(&self, cx: &Context<'_, Self>) -> AnyElement {
        let trigger = button("inventory-refresh", Tone::Plain, cx)
            .debug_selector(|| "inventory-refresh".into())
            .rounded_full()
            .icon(DesignIcon::Ellipsis)
            .w(px(28.))
            .px_0()
            .accessibility_label(tr(cx, "instances.more"))
            .tooltip(tr(cx, "instances.more"));
        let disabled = self.disabled() || self.active.is_some() || self.working;
        let panel = cx.entity();
        quiet_dropdown(trigger, Anchor::TopLeft, disabled, move |menu, _, cx| {
            menu.item(Self::refresh_item(
                panel.clone(),
                "content-index.refresh",
                RefreshMode::Normal,
                cx,
            ))
            .item(Self::refresh_item(
                panel.clone(),
                "content-index.revalidate",
                RefreshMode::Revalidate,
                cx,
            ))
        })
    }

    fn refresh_item(
        panel: axlauncher_ui::Entity<ContentIndexDebug>,
        key: &'static str,
        mode: RefreshMode,
        cx: &axlauncher_ui::App,
    ) -> QuietMenuItem {
        QuietMenuItem::new(tr(cx, key))
            .on_click(move |_, cx| panel.update(cx, |panel, cx| panel.refresh(mode, cx)))
    }
}
