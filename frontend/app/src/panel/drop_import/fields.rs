// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::Review;
use crate::{i18n::tr, project_content::kind_label};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    Anchor, AnyElement, App, Context, Div, ElementId, NoteTone, QuietMenuItem, Window,
    cart_field_trigger, cart_row_status, div, h_flex, quiet_dropdown,
};
use axlauncher_ui::{
    DialogFooter, WindowExt, cart_field, cart_note, page_scroll, primary_button, rems,
    secondary_button, v_flex,
};

impl Review {
    fn picker(
        id: impl Into<ElementId>,
        label: String,
        selected: Option<usize>,
        choices: Vec<String>,
        choose: impl Fn(&mut Review, usize, &mut Window, &mut Context<'_, Review>) + Copy + 'static,
        cx: &Context<'_, Review>,
    ) -> AnyElement {
        let trigger = cart_field_trigger(id, label, None, false, cx);
        let view = cx.entity().downgrade();
        quiet_dropdown(trigger, Anchor::TopLeft, false, move |mut menu, _, _| {
            for (index, label) in choices.iter().enumerate() {
                let view = view.clone();
                menu = menu.item(
                    QuietMenuItem::new(label.clone())
                        .checked(selected == Some(index))
                        .on_click(move |window, cx| {
                            if let Some(form) = view.upgrade() {
                                form.update(cx, |form, cx| choose(form, index, window, cx));
                                cx.refresh_windows();
                            }
                        }),
                );
            }
            menu
        })
    }
}

fn file_row(name: &str, kind: &str, cx: &App) -> Div {
    h_flex()
        .gap_2()
        .w_full()
        .child(div().min_w_0().flex_1().truncate().child(name.to_owned()))
        .child(cart_row_status(kind.to_owned(), NoteTone::Muted, cx))
}

impl Review {
    pub(super) fn body(&self, cx: &Context<'_, Self>) -> Div {
        let label = self.selected().map_or_else(
            || tr(cx, "home.choose-instance").to_owned(),
            |target| target.label.clone(),
        );
        let picker = Self::picker(
            "drop-target",
            label,
            self.target,
            self.targets
                .iter()
                .map(|target| format!("{} · {}", target.label, target.detail))
                .collect(),
            |form, index, window, cx| {
                form.target = Some(index);
                form.load_worlds(window, cx);
            },
            cx,
        );
        let mut body = v_flex()
            .gap_3()
            .child(cart_field(tr(cx, "drop.target"), picker, cx));
        if self.needs_world() && self.target.is_some() {
            if let Some(key) = self.status {
                body = body.child(cart_note(tr(cx, key), NoteTone::Muted, None, cx));
            } else {
                let label = self
                    .world
                    .and_then(|index| self.worlds.get(index))
                    .cloned()
                    .unwrap_or_else(|| tr(cx, "drop.choose-world").to_owned());
                let picker = Self::picker(
                    "drop-world",
                    label,
                    self.world,
                    self.worlds.clone(),
                    |form, index, _, _| form.world = Some(index),
                    cx,
                );
                body = body.child(cart_field(tr(cx, "content-cart.world"), picker, cx));
            }
        }
        body.child(self.rows(cx))
            .child(cart_note(tr(cx, "drop.note"), NoteTone::Muted, None, cx))
    }

    fn rows(&self, cx: &Context<'_, Self>) -> impl IntoElement + use<> {
        let mut rows = v_flex().gap_2();
        for (index, row) in self.batch.resources.iter().enumerate() {
            if let Some(kind) = row.archive.unambiguous_kind() {
                rows = rows.child(file_row(&row.name, kind_label(kind, cx), cx));
            } else {
                let selected = row
                    .archive
                    .choices()
                    .position(|kind| Some(kind) == row.kind);
                let label = row
                    .kind
                    .map_or_else(|| tr(cx, "drop.choose-kind"), |kind| kind_label(kind, cx));
                let choices = row
                    .archive
                    .choices()
                    .map(|kind| kind_label(kind, cx).to_owned())
                    .collect();
                let picker = Self::picker(
                    ("drop-kind", index),
                    label.to_owned(),
                    selected,
                    choices,
                    move |form, choice, window, cx| {
                        let row = &mut form.batch.resources[index];
                        row.kind = row.archive.choices().nth(choice);
                        form.load_worlds(window, cx);
                    },
                    cx,
                );
                rows = rows.child(cart_field(row.name.clone(), picker, cx));
            }
        }
        for pack in &self.batch.packs {
            rows = rows.child(file_row(pack.name(), tr(cx, "drop.review-pack"), cx));
        }
        for name in &self.batch.skipped {
            rows = rows.child(file_row(name, tr(cx, "drop.skipped"), cx));
        }
        let count = self.batch.resources.len() + self.batch.packs.len() + self.batch.skipped.len();
        if count <= 5 {
            rows
        } else {
            v_flex().h(rems(15.)).child(page_scroll("drop-files", rows))
        }
    }

    pub(super) fn footer(
        &self,
        cx: &Context<'_, Self>,
        confirm: impl Fn(&Self, &mut Window, &mut App) + 'static,
    ) -> DialogFooter {
        let cancel = secondary_button("drop-cancel", false, cx)
            .label(tr(cx, "modpacks.cancel"))
            .on_click(|_, window, cx| window.close_dialog(cx));
        let disabled = self.target.is_none() || self.items().len() != self.batch.resources.len();
        let submit = primary_button("drop-import", disabled, cx)
            .label(tr(cx, "library.import"))
            .on_click(cx.listener(move |form, _, window, cx| {
                window.close_dialog(cx);
                confirm(form, window, cx);
            }));
        DialogFooter::new().child(cancel).child(submit)
    }
}
