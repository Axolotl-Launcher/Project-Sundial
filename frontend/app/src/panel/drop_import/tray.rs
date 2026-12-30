// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Destination groups for the pending selection. Removing a row only edits the batch.

use super::{ResourceKind, Review};
use crate::i18n::tr;
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, App, Context, DesignIcon, Div, Icon, Window, WindowExt, cart_caption,
    cart_list_title, cart_remove_button, cart_row_name, cart_row_text, div, h_flex, rems, v_flex,
};

#[derive(Clone, Copy)]
enum Item {
    Resource(usize),
    Pack(usize),
    Skipped(usize),
}

pub(super) fn group(key: &'static str, count: usize, cx: &App) -> Div {
    h_flex()
        .justify_between()
        .w_full()
        .pt_2()
        .child(cart_list_title(tr(cx, key), cx))
        .child(cart_caption(count.to_string(), cx))
}

fn file(name: &str, detail: &str, icon: DesignIcon, cx: &App) -> Div {
    h_flex()
        .gap_3()
        .flex_1()
        .min_w_0()
        .child(
            div()
                .flex_none()
                .size(rems(2.25))
                .rounded_lg()
                .flex()
                .items_center()
                .justify_center()
                .bg(cx.theme().muted)
                .child(
                    Icon::new(icon)
                        .size(rems(1.125))
                        .text_color(cx.theme().muted_foreground),
                ),
        )
        .child(cart_row_text(
            cart_row_name(name.to_owned(), cx),
            detail.to_owned(),
            cx,
        ))
}

impl Review {
    pub(super) fn resource_row(&self, name: &str, kind: ResourceKind, cx: &App) -> Div {
        let (icon, folder) = match kind {
            ResourceKind::Mod => (DesignIcon::Puzzle, "mods"),
            ResourceKind::ResourcePack => (DesignIcon::Layers, "resourcepacks"),
            ResourceKind::ShaderPack => (DesignIcon::Sun, "shaderpacks"),
            ResourceKind::DataPack => (DesignIcon::FileCode, "datapacks"),
            _ => (DesignIcon::Files, ""),
        };
        let description =
            if kind == ResourceKind::DataPack && self.status == Some("content-cart.no-worlds") {
                tr(cx, "drop.no-world").to_owned()
            } else {
                format!(
                    "{} · {folder}",
                    crate::project_content::kind_label(kind, cx)
                )
            };
        file(name, &description, icon, cx)
    }

    fn row(&self, item: Item, content: Div, cx: &Context<'_, Self>) -> Div {
        let id = match item {
            Item::Resource(i) => ("drop-resource", i),
            Item::Pack(i) => ("drop-pack", i),
            Item::Skipped(i) => ("drop-skip", i),
        };
        let remove = cart_remove_button(id, tr(cx, "drop.remove"), cx)
            .icon(DesignIcon::Trash)
            .on_click(cx.listener(move |form, _, window, cx| {
                form.remove(item, window, cx);
            }));
        h_flex()
            .gap_2()
            .w_full()
            .py_1()
            .child(div().flex_1().min_w_0().child(content))
            .child(remove)
    }

    fn remove(&mut self, item: Item, window: &mut Window, cx: &mut Context<'_, Self>) {
        match item {
            Item::Resource(i) => {
                self.batch.resources.remove(i);
            }
            Item::Pack(i) => {
                self.batch.packs.remove(i);
            }
            Item::Skipped(i) => {
                self.batch.skipped.remove(i);
            }
        }

        if self.batch.resources.is_empty()
            && self.batch.packs.is_empty()
            && self.batch.skipped.is_empty()
        {
            window.close_dialog(cx);
        }
        cx.refresh_windows();
    }

    pub(super) fn groups(
        &self,
        resources: impl Iterator<Item = (usize, Div)>,
        cx: &Context<'_, Self>,
    ) -> Div {
        let mut rows = v_flex().gap_1().w_full();
        for (i, row) in resources {
            rows = rows.child(self.row(Item::Resource(i), row, cx));
        }
        if !self.batch.packs.is_empty() {
            rows = rows.child(group("drop.create", self.batch.packs.len(), cx));
        }
        for (i, (_, pack)) in self.batch.packs.iter().enumerate() {
            let item = file(
                pack.name(),
                tr(cx, "drop.review-pack"),
                DesignIcon::Package,
                cx,
            );
            rows = rows.child(self.row(Item::Pack(i), item, cx));
        }
        if !self.batch.skipped.is_empty() {
            rows = rows.child(group("drop.skip", self.batch.skipped.len(), cx));
        }
        for (i, (_, name)) in self.batch.skipped.iter().enumerate() {
            let item = file(name, tr(cx, "drop.skipped"), DesignIcon::Files, cx);
            rows = rows.child(self.row(Item::Skipped(i), item, cx));
        }
        rows
    }
}
