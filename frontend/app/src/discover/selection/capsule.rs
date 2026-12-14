// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! The floating selection capsule: the checked count, representative icons,
//! clear and next, with the pending list unfolding above it.

use axlauncher_core::desktop::content::ResourceKind;
use axlauncher_core::desktop::content_catalog::ProjectKind;
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    AnyElement, App, Button, ButtonVariants, CAPSULE_BOTTOM, ConfirmationKind, Context, IconName,
    IntoElement, Window, capsule_art, capsule_count, capsule_next, capsule_rule, div, h_flex,
    motion, open_quiet_confirmation, px, search_input, selection_capsule, selection_sheet, v_flex,
};

use super::super::Discover;
use super::super::project_icon::icon_image;
use super::is_checked;
use crate::content_cart::rows::{CartRow, RowDetail, RowRole, cart_rows};
use crate::i18n::{interpolate, tr};

/// Project icons shown in the capsule before the rest are left to the list.
const CAPSULE_ICONS: usize = 3;
/// How far the capsule rises while it appears.
const CAPSULE_TRAVEL: axlauncher_ui::Pixels = px(24.);
/// How far the pending list rises from the capsule.
const SHEET_TRAVEL: axlauncher_ui::Pixels = px(10.);

impl Discover {
    /// The capsule while the active list has entries. It hides once the list
    /// is empty, and while a full page covers the results.
    pub(in crate::discover) fn render_capsule(
        &self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Option<AnyElement> {
        let key = self.cart_key()?;
        if self.cart.entries(&key).next().is_none()
            || self.stashed.is_some()
            || self.checkout.is_some()
        {
            return None;
        }
        let rows = self.pending_rows();
        let picked = rows.iter().filter(|row| row.role != RowRole::Dependency);
        let total = picked.clone().count();
        let checked = picked.filter(|row| is_checked(row));
        let selected = checked.clone().count();
        let art = self.capsule_icons(checked, window, cx);
        let sheet = self
            .presentation
            .selection_open
            .then(|| self.render_sheet(rows, selected, total, window, cx));
        let capsule = self.capsule_bar(selected, art, cx);
        let stack = v_flex()
            .absolute()
            .left_0()
            .right_0()
            .bottom(CAPSULE_BOTTOM)
            .items_center()
            .gap_3()
            .children(sheet)
            .child(capsule);
        Some(
            motion::rise_in(
                stack,
                "content-cart-capsule-enter",
                CAPSULE_BOTTOM,
                CAPSULE_TRAVEL,
            )
            .into_any_element(),
        )
    }

    /// Up to three icons of the selected projects, overlapping one another.
    fn capsule_icons<'a>(
        &self,
        checked: impl Iterator<Item = &'a CartRow>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Vec<axlauncher_ui::Div> {
        checked
            .take(CAPSULE_ICONS)
            .enumerate()
            .map(|(index, row)| {
                let icon = icon_image(row.icon_url.as_deref(), &self.images, window, cx);
                capsule_art(index == 0, cx).child(icon)
            })
            .collect()
    }

    /// The count that unfolds the list, the icons, clear and next.
    fn capsule_bar(
        &self,
        selected: usize,
        art: Vec<axlauncher_ui::Div>,
        cx: &Context<'_, Self>,
    ) -> impl IntoElement + use<> {
        selection_capsule(cx)
            .id("content-cart-capsule")
            .occlude()
            .child(
                capsule_count(
                    "content-cart-toggle-list",
                    self.capsule_label(selected, cx),
                    cx,
                )
                .toggled(self.presentation.selection_open)
                .on_click(cx.listener(Self::toggle_sheet)),
            )
            .child(capsule_rule(cx))
            .child(h_flex().children(art))
            .child(
                Button::new("content-cart-clear")
                    .ghost()
                    .label(tr(cx, "content-cart.clear-short"))
                    .on_click(cx.listener(|view, _, window, cx| view.confirm_clear(window, cx))),
            )
            .child(
                capsule_next(
                    "content-cart-review-pending",
                    selected == 0 || self.cart_inventory_checking(),
                    cx,
                )
                .label(tr(cx, "content-cart.next"))
                .icon(IconName::ArrowRight)
                .on_click(cx.listener(|view, _, window, cx| view.review_pending(window, cx))),
            )
    }

    fn toggle_sheet(
        &mut self,
        _: &axlauncher_ui::ClickEvent,
        _: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.presentation.selection_open = !self.presentation.selection_open;
        cx.notify();
    }

    fn render_sheet(
        &self,
        rows: Vec<CartRow>,
        selected: usize,
        total: usize,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let sheet = selection_sheet(cx)
            .id("content-cart-sheet")
            .occlude()
            .child(self.render_cart_header(&rows, selected, total, window, cx))
            .child(
                div().px_3().pb_2().child(
                    search_input(&self.cart_filter, true, false, cx)
                        .id("content-cart-filter")
                        .aria_label(tr(cx, "content-cart.search")),
                ),
            )
            .child(self.render_cart_rows(rows, window, cx));
        motion::unfold_above(sheet, "content-cart-sheet", SHEET_TRAVEL).into_any_element()
    }

    /// Rows of the active list with the dependencies its latest plan adds.
    fn pending_rows(&self) -> Vec<CartRow> {
        let Some(key) = self.cart_key() else {
            return Vec::new();
        };
        let data_pack = key.1 == ResourceKind::DataPack;
        let plan = if data_pack {
            None
        } else {
            self.cart.plan(&key)
        };
        let mut rows = cart_rows(self.cart.entries(&key), plan);
        if data_pack {
            rows.iter_mut()
                .filter(|row| row.detail == RowDetail::Checking)
                .for_each(|row| row.detail = RowDetail::ChooseWorld);
        }
        rows
    }

    /// The checked projects, excluding dependencies, with the kind they share.
    fn capsule_label(&self, selected: usize, cx: &App) -> String {
        let kind = self
            .cart_key()
            .and_then(|key| ProjectKind::for_resource(key.1))
            .map_or("", |kind| {
                super::super::project_labels::kind_label(kind, cx)
            });
        interpolate(
            tr(cx, "content-cart.selected-count"),
            &[("count", &selected.to_string()), ("kind", kind)],
        )
    }

    /// Clearing affects pending entries only, after the player confirms.
    fn confirm_clear(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let entity = cx.weak_entity();
        let (title, description) = (
            tr(cx, "content-cart.clear-title"),
            tr(cx, "content-cart.clear-description"),
        );
        let actions = (
            tr(cx, "discover.cancel"),
            tr(cx, "content-cart.clear-short"),
        );
        open_quiet_confirmation(
            window,
            cx,
            ConfirmationKind::Destructive,
            title,
            description,
            actions,
            move |_, cx| Self::clear_confirmed(&entity, cx),
        );
    }

    fn clear_confirmed(entity: &axlauncher_ui::WeakEntity<Self>, cx: &mut App) {
        let cleared = entity.update(cx, |view, cx| {
            view.presentation.selection_open = false;
            view.change_cart(cx, |cart, key| cart.clear(key));
        });
        if let Err(error) = cleared {
            tracing::debug!(%error, "Discover closed before clearing the list");
        }
    }
}
