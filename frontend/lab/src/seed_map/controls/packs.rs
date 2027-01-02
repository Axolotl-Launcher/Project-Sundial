// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::{SeedMap, data_packs::Input};
use crate::i18n::tr;
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, Anchor, AnyElement, Context, DesignIcon, FontWeight, Label, h_flex, page_scroll,
    px, quiet_popover_at, quiet_tooltip, secondary_button, square_icon_button, v_flex,
};

impl SeedMap {
    pub(super) fn pack_menu(&self, cx: &Context<'_, Self>) -> AnyElement {
        let busy = self.packs.loading.is_some();
        let active = self.packs.active.as_ref();
        let label = if busy {
            tr(cx, "seed-map.pack.loading").to_owned()
        } else if let Some(packs) = active {
            match packs.names().len() {
                0 => tr(cx, "seed-map.pack.saved-generator").to_owned(),
                count => tr(cx, "seed-map.pack.count").replace("{count}", &count.to_string()),
            }
        } else {
            tr(cx, "seed-map.pack.title").to_owned()
        };
        let icon = if busy {
            DesignIcon::Clock
        } else {
            DesignIcon::Package
        };
        let trigger = if self.split.width() < 900. {
            square_icon_button("map-data-packs", icon, label, active.is_some(), cx)
        } else {
            secondary_button("map-data-packs", false, cx)
                .icon(icon)
                .label(label)
        };
        quiet_popover_at(
            "map-pack-menu",
            trigger,
            Anchor::TopRight,
            busy,
            cx,
            self.pack_content(cx),
        )
    }

    fn pack_content(&self, cx: &Context<'_, Self>) -> AnyElement {
        let clear = secondary_button("map-pack-clear", false, cx)
            .label(tr(cx, "seed-map.pack.clear"))
            .on_click(cx.listener(|map, _, window, cx| {
                map.clear_packs(cx);
                window.focus(&map.focus, cx);
            }));
        let archive = secondary_button("map-pack-archive", false, cx)
            .icon(DesignIcon::Package)
            .label(tr(cx, "seed-map.pack.archive"))
            .on_click(cx.listener(|map, _, window, cx| map.import(Input::Archive, window, cx)));
        let folder = secondary_button("map-pack-folder", false, cx)
            .icon(DesignIcon::FolderOpen)
            .label(tr(cx, "seed-map.pack.folder"))
            .on_click(cx.listener(|map, _, window, cx| map.import(Input::Folder, window, cx)));
        let title = Label::new(tr(cx, "seed-map.pack.title")).font_weight(FontWeight::BOLD);
        let header = h_flex()
            .justify_between()
            .child(title)
            .when(self.packs.active.is_some(), |row| row.child(clear));
        let mut body = v_flex().w(px(344.)).gap_2().child(header);
        if let Some(packs) = &self.packs.active {
            body = body.child(self.pack_status(packs, cx));
        }
        body.child(
            Label::new(tr(cx, "seed-map.pack.hint"))
                .text_xs()
                .text_color(cx.theme().muted_foreground),
        )
        .child(h_flex().gap_2().child(archive).child(folder))
        .into_any_element()
    }

    fn pack_status(
        &self,
        packs: &axlauncher_core::desktop::seed_map::DataPacks,
        cx: &Context<'_, Self>,
    ) -> AnyElement {
        let count = tr(cx, "seed-map.pack.summary")
            .replace(
                "{biomes}",
                &packs.biomes(self.dimension).count().to_string(),
            )
            .replace(
                "{structures}",
                &packs.features(self.dimension).count().to_string(),
            );
        let mut stack = v_flex();
        for (i, name) in packs.names().enumerate() {
            let text = format!("{}. {name}", i + 1);
            stack = stack.child(
                v_flex()
                    .id(("map-pack-entry", i))
                    .flex_none()
                    .h_6()
                    .justify_center()
                    .child(
                        Label::new(text.clone())
                            .id(("map-pack-name", i))
                            .truncate()
                            .text_sm(),
                    )
                    .tooltip(move |window, cx| quiet_tooltip(text.clone(), window, cx)),
            );
        }
        if packs.names().len() > 4 {
            stack = v_flex()
                .h_24()
                .child(page_scroll("map-pack-stack", stack.pr_3()));
        }
        let mut body = v_flex()
            .gap_2()
            .child(stack)
            .child(Label::new(count).text_sm());
        let warnings = [
            (packs.estimated(), "seed-map.pack.approximate"),
            (packs.incomplete(), "seed-map.pack.incomplete"),
        ];
        for (_, key) in warnings.into_iter().filter(|(show, _)| *show) {
            body = body.child(
                Label::new(tr(cx, key))
                    .id(format!("map-pack-warning:{key}"))
                    .text_xs()
                    .text_color(cx.theme().warning),
            );
        }
        body.into_any_element()
    }
}
