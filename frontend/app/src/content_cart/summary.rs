// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! The review's side column: where the content goes, how much it adds, and
//! the action that hands the plan to the installer.

use std::collections::BTreeSet;

use axlauncher_core::desktop::content::{ContentPlan, ResourceKind, UnresolvedReason};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    AnyElement, Button, ButtonVariants, Checkbox, Context, DesignIcon, Disableable, Icon,
    IntoElement, Label, checkout_action, checkout_card, checkout_heading, checkout_note,
    checkout_row, checkout_summary, checkout_summary_line, checkout_target, checkout_total, h_flex,
    v_flex,
};

use super::super::rows::requested_root;
use super::{Review, ReviewEvent, State};
use crate::byte_size::byte_size;
use crate::i18n::{interpolate, tr};

impl Review {
    pub(super) fn summary(&self, cx: &mut Context<'_, Self>) -> AnyElement {
        v_flex()
            .gap_5()
            .child(self.target_section(cx))
            .child(self.totals(cx))
            .children(self.status(cx))
            .child(checkout_note(tr(cx, "content-cart.effect-note"), cx))
            .into_any_element()
    }

    fn target_section(&self, cx: &Context<'_, Self>) -> AnyElement {
        let target = &self.request.target;
        let valid = !matches!(self.state, State::Failed(_));
        v_flex()
            .gap_4()
            .child(checkout_heading(
                tr(cx, "content-cart.target"),
                None::<AnyElement>,
                cx,
            ))
            .child(
                checkout_card(cx).child(
                    checkout_row(
                        "content-cart-target",
                        Icon::new(DesignIcon::Box).size_6(),
                        axlauncher_ui::checkout_row_name(target.name.clone(), cx),
                        target.detail.clone(),
                        cx,
                    )
                    .border_b_0()
                    .child(checkout_target(valid, cx)),
                ),
            )
            .into_any_element()
    }

    fn added_dependencies(&self, plan: &ContentPlan) -> usize {
        let roots: BTreeSet<_> = self.request.roots.iter().collect();

        plan.installs()
            .filter(|(project, _, _)| {
                !roots.contains(requested_root(project, plan.notes()).unwrap_or(project))
            })
            .count()
            + plan.enables().count()
    }

    /// The counts, the total size and the install action.
    fn totals(&self, cx: &mut Context<'_, Self>) -> AnyElement {
        let plan = self.plan.as_ref();
        let added = plan.map_or(0, |plan| self.added_dependencies(plan));
        let files = plan.map_or(0, |plan| plan.installs().count());
        let size = plan.map_or_else(|| "—".to_owned(), |plan| byte_size(plan.total_bytes()));
        let count = |value: usize| {
            interpolate(
                tr(cx, "content-cart.count"),
                &[("count", &value.to_string())],
            )
        };
        checkout_summary(cx)
            .child(Label::new(tr(cx, "content-cart.summary")).text_base())
            .child(checkout_summary_line(
                tr(cx, selected_key(self.request.kind)),
                count(self.request.roots.len()),
                cx,
            ))
            .child(checkout_summary_line(
                tr(cx, "content-cart.summary-dependencies"),
                count(added),
                cx,
            ))
            .child(checkout_total(
                interpolate(
                    tr(cx, "content-cart.file-count"),
                    &[("count", &files.to_string())],
                ),
                size,
                cx,
            ))
            .when(self.has_alpha(), |summary| {
                summary.child(self.alpha_confirmation(cx))
            })
            .child(
                h_flex()
                    .w_full()
                    .justify_between()
                    .pt_2()
                    .child(
                        Button::new("content-cart-back")
                            .ghost()
                            .label(tr(cx, "discover.back-to-results"))
                            .disabled(self.state == State::Installing)
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(ReviewEvent::Close))),
                    )
                    .child(self.primary_action(cx)),
            )
            .into_any_element()
    }

    fn alpha_confirmation(&self, cx: &Context<'_, Self>) -> Checkbox {
        Checkbox::new("content-cart-alpha")
            .label(tr(cx, "content-cart.confirm-alpha"))
            .checked(self.alpha_confirmed)
            .disabled(self.state != State::Ready)
            .on_click(cx.listener(|view, checked: &bool, _, cx| {
                view.alpha_confirmed = *checked;
                cx.notify();
            }))
    }

    fn primary_action(&self, cx: &mut Context<'_, Self>) -> Button {
        let retry = self.state == State::Ready
            && self
                .plan
                .iter()
                .flat_map(ContentPlan::unresolved)
                .any(|item| {
                    item.reason == UnresolvedReason::Catalog || item.unavailable_fallback.is_some()
                });
        if retry || matches!(self.state, State::Failed(_)) {
            return checkout_action("content-cart-retry", false, cx)
                .label(tr(cx, "content-cart.review-again"))
                .on_click(cx.listener(|view, _, window, cx| view.reload(window, cx)));
        }
        let nothing_to_write = self.plan.as_ref().is_some_and(|plan: &ContentPlan| {
            plan.installs().next().is_none() && plan.enables().next().is_none()
        });
        let key = if nothing_to_write {
            "content-cart.done"
        } else {
            "content-cart.install-group"
        };
        checkout_action("content-cart-install", self.ready_plan().is_none(), cx)
            .icon(DesignIcon::Download)
            .label(tr(cx, key))
            .loading(self.state == State::Installing)
            .on_click(cx.listener(|view, _, window, cx| view.install(window, cx)))
    }

    fn status(&self, cx: &Context<'_, Self>) -> Option<Label> {
        let key = match self.state {
            State::Loading => "content-cart.checking",
            State::Installing => "content-cart.creating-task",
            State::Failed(message) => message,
            State::Ready | State::ChooseWorld | State::Admitted => return None,
        };
        Some(Label::new(tr(cx, key)).text_sm())
    }
}

/// The heading for the chosen projects of each kind, such as "selected mods".
pub(super) fn selected_key(kind: ResourceKind) -> &'static str {
    match kind {
        ResourceKind::Mod => "content-cart.selected-mods",
        ResourceKind::ResourcePack => "content-cart.selected-resource-packs",
        ResourceKind::ShaderPack => "content-cart.selected-shader-packs",
        ResourceKind::DataPack => "content-cart.selected-data-packs",
        _ => "content-cart.selected",
    }
}
