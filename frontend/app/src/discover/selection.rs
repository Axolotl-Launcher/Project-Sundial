// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! The pending list for the bound instance: what is selected, the
//! dependencies the background plan adds, and the controls to check or
//! remove each entry.

use axlauncher_core::desktop::content::{ResourceKind, UnresolvedReason};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    AnyElement, App, AppContext, CheckboxState, Context, Div, Entity, InputState, IntoElement,
    TagKind, Window, cart_art, cart_header_action, cart_list_header, cart_list_title,
    cart_remove_button, cart_row, cart_row_name, cart_row_text, div, h_flex, list_badge, px,
    quiet_row_checkbox, tag, v_flex,
};

use super::Discover;
use super::project_icon::icon_image;
use crate::content_cart::rows::{CartRow, RowDetail, RowRole};
use crate::i18n::{interpolate, tr};

#[path = "selection/capsule.rs"]
mod capsule;

/// Width of the remove action, kept as a gap on dependency rows.
const REMOVE_SLOT: axlauncher_ui::Pixels = px(24.);

impl Discover {
    /// The list search field; typing redraws the panel's rows.
    pub(in crate::discover) fn new_cart_filter(
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Entity<InputState> {
        let filter =
            cx.new(|cx| InputState::new(window, cx).placeholder(tr(cx, "content-cart.search")));
        cx.observe(&filter, |_, _, cx| cx.notify()).detach();
        filter
    }

    pub(super) fn render_cart_header(
        &self,
        rows: &[CartRow],
        selected: usize,
        total: usize,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Div {
        let state = match selected {
            0 => CheckboxState::Unchecked,
            count if count == total => CheckboxState::Checked,
            _ => CheckboxState::Indeterminate,
        };
        let dependencies = rows.len() - total;
        let count = format!("{}/{}", selected + dependencies, rows.len());
        let change = cx.listener(|view, state: &CheckboxState, _, cx| {
            let checked = *state == CheckboxState::Checked;
            view.change_cart(cx, |cart, key| cart.set_all_checked(key, checked));
        });
        cart_list_header()
            .child(
                h_flex()
                    .gap_2p5()
                    .child(
                        quiet_row_checkbox(
                            "content-cart-all",
                            tr(cx, "content-cart.select-all"),
                            state,
                            total == 0,
                            window,
                            cx,
                        )
                        .on_change(move |next, _, window, cx| change(&next, window, cx)),
                    )
                    .child(cart_list_title(self.cart_title(cx), cx))
                    .child(tag("content-cart-count", TagKind::Count, count, cx)),
            )
            .child(
                cart_header_action(
                    "content-cart-remove-selected",
                    tr(cx, "content-cart.remove-selected"),
                    selected == 0,
                    cx,
                )
                .on_click(cx.listener(|view, _, _, cx| {
                    view.change_cart(cx, |cart, key| cart.remove_checked(key))
                })),
            )
    }

    fn cart_title(&self, cx: &App) -> &'static str {
        let key = match self.cart_key().map(|key| key.1) {
            Some(ResourceKind::Mod) => "content-cart.selected-mods",
            Some(ResourceKind::ResourcePack) => "content-cart.selected-resource-packs",
            Some(ResourceKind::ShaderPack) => "content-cart.selected-shader-packs",
            Some(ResourceKind::DataPack) => "content-cart.selected-data-packs",
            _ => "content-cart.selected",
        };
        tr(cx, key)
    }

    pub(super) fn render_cart_rows(
        &self,
        rows: Vec<CartRow>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> impl IntoElement + use<> {
        let filter = self.cart_filter.read(cx).value().trim().to_lowercase();
        let empty = rows.is_empty().then(|| self.cart_empty_hint(cx));
        let rows: Vec<_> = rows
            .into_iter()
            .filter(|row| filter.is_empty() || row.name.to_lowercase().contains(&filter))
            .enumerate()
            .map(|(index, row)| self.render_cart_row(index, row, window, cx))
            .collect();
        v_flex()
            .id("content-cart-rows")
            .w_full()
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .children(rows)
            .children(empty)
    }

    fn cart_empty_hint(&self, cx: &App) -> Div {
        let key = if self.cart_key().is_some() {
            "content-cart.empty"
        } else {
            "content-cart.empty-unbound"
        };
        axlauncher_ui::cart_hint(tr(cx, key), cx)
    }

    fn render_cart_row(
        &self,
        index: usize,
        row: CartRow,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let dependency = row.role == RowRole::Dependency;
        let name = cart_row_name(row.name.clone(), cx).when(dependency, |line| {
            line.child(list_badge(tr(cx, "content-cart.dependency"), cx))
        });
        let art = cart_art(cx).child(icon_image(
            row.icon_url.as_deref(),
            &self.images,
            window,
            cx,
        ));
        let detail = detail_text(&row.detail, cx);
        cart_row(("content-cart-row", index), index, cx)
            .child(self.row_checkbox(index, &row, window, cx))
            .child(art)
            .child(cart_row_text(name, detail, cx))
            .child(self.row_remove(index, &row, cx))
            .into_any_element()
    }

    fn row_checkbox(
        &self,
        index: usize,
        row: &CartRow,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let state = if is_checked(row) {
            CheckboxState::Checked
        } else {
            CheckboxState::Unchecked
        };
        let dependency = row.role == RowRole::Dependency;
        let project = row.project.clone();
        let change = cx.listener(move |view, state: &CheckboxState, _, cx| {
            let checked = *state == CheckboxState::Checked;
            view.change_cart(cx, |cart, key| cart.set_checked(key, &project, checked));
        });
        quiet_row_checkbox(
            ("content-cart-check", index),
            row.name.clone(),
            state,
            dependency,
            window,
            cx,
        )
        .on_change(move |next, _, window, cx| change(&next, window, cx))
        .into_any_element()
    }

    fn row_remove(&self, index: usize, row: &CartRow, cx: &mut Context<'_, Self>) -> AnyElement {
        if row.role == RowRole::Dependency {
            return div().size(REMOVE_SLOT).flex_shrink_0().into_any_element();
        }
        let label = interpolate(tr(cx, "content-cart.remove"), &[("name", &row.name)]);
        let project = row.project.clone();
        cart_remove_button(("content-cart-remove", index), label, cx)
            .on_click(cx.listener(move |view, _, _, cx| {
                view.change_cart(cx, |cart, key| cart.remove(key, &project))
            }))
            .into_any_element()
    }
}

pub(super) fn is_checked(row: &CartRow) -> bool {
    match row.role {
        RowRole::Picked { checked } => checked,
        RowRole::Dependency => true,
    }
}

fn detail_text(detail: &RowDetail, cx: &App) -> String {
    let key = match detail {
        RowDetail::Version { label, fallback } => {
            return match fallback {
                Some(platform) => {
                    let source = super::provider_label((*platform).into());
                    interpolate(
                        tr(cx, "content-cart.version-fallback"),
                        &[("version", label), ("source", source)],
                    )
                }
                None => label.clone(),
            };
        }
        RowDetail::Checking => "content-cart.checking",
        RowDetail::Unselected => "content-cart.unselected",
        RowDetail::ChooseWorld => "content-cart.choose-world",
        RowDetail::Enable => "content-cart.enable",
        RowDetail::Installed => "content-cart.satisfied-group",
        RowDetail::Unresolved(reason) => unresolved_key(*reason),
    };
    tr(cx, key).to_owned()
}

fn unresolved_key(reason: UnresolvedReason) -> &'static str {
    match reason {
        UnresolvedReason::NoCompatibleVersion => "content-cart.no-compatible-version",
        UnresolvedReason::ProjectUnavailable => "content-cart.project-unavailable",
        UnresolvedReason::ManualOnly => "content-cart.manual-only",
        UnresolvedReason::Catalog => "content-cart.catalog-error",
    }
}
