// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! What the review could not resolve, each with the reason and, where one
//! exists, the source it could not fall back to.

use std::collections::BTreeSet;

use axlauncher_core::desktop::content::{ContentPlan, ProjectRef, Unresolved, UnresolvedReason};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    AnyElement, App, Context, ElementId, IntoElement, checkout_card, checkout_heading,
    checkout_row, checkout_row_name, checkout_state, v_flex,
};

use super::{Review, display_name, initial_icon};
use crate::i18n::{interpolate, tr};

impl Review {
    pub(super) fn unresolved_section(
        &self,
        plan: &ContentPlan,
        cx: &Context<'_, Review>,
    ) -> Option<AnyElement> {
        let mut seen = BTreeSet::new();
        let rows: Vec<_> = plan
            .unresolved()
            .iter()
            .filter_map(|item| {
                let key = unresolved_key(item.reason);
                let project = item.project.as_ref().map(ProjectRef::as_str);
                let version = item.version.as_ref().map(|version| version.as_str());
                seen.insert((key, project, version)).then_some(())?;
                let id = ElementId::from((
                    ElementId::from(key),
                    format!(
                        "{}:{}",
                        project.unwrap_or_default(),
                        version.unwrap_or_default()
                    ),
                ));
                Some(self.unresolved_row(plan, item, id, cx))
            })
            .collect();
        (!rows.is_empty()).then(|| {
            v_flex()
                .gap_4()
                .child(checkout_heading(
                    tr(cx, "content-cart.unresolved-group"),
                    None::<AnyElement>,
                    cx,
                ))
                .child(checkout_card(cx).children(rows))
                .into_any_element()
        })
    }

    fn unresolved_row(
        &self,
        plan: &ContentPlan,
        item: &Unresolved,
        id: ElementId,
        cx: &Context<'_, Self>,
    ) -> AnyElement {
        let project = item.project.as_ref();
        let version = item.version.as_ref().map(|version| version.as_str());
        let name = project
            .map(|project| display_name(plan, project))
            .or(version)
            .unwrap_or_else(|| tr(cx, "content-cart.unknown"));
        let source_id = project
            .map(ProjectRef::as_str)
            .or(version)
            .unwrap_or_default();
        let detail = v_flex()
            .gap_1()
            .child(unresolved_detail(item, cx))
            .children(self.source_line(
                plan,
                source_id,
                plan.sources().unresolved_by(item),
                false,
                cx,
            ))
            .children(project.and_then(|project| self.suggested_sources(plan, project, cx)));
        checkout_row(
            id,
            initial_icon(name, cx),
            checkout_row_name(name.to_owned(), cx),
            detail,
            cx,
        )
        .child(checkout_state(false, cx).size_5())
        .into_any_element()
    }
}

pub(crate) fn unresolved_key(reason: UnresolvedReason) -> &'static str {
    match reason {
        UnresolvedReason::MinecraftVersion => "content-cart.wrong-game",
        UnresolvedReason::Loader => "content-cart.wrong-loader",
        UnresolvedReason::NoCompatibleVersion => "content-cart.no-compatible-version",
        UnresolvedReason::ProjectUnavailable => "content-cart.project-unavailable",
        UnresolvedReason::ManualOnly => "content-cart.manual-only",
        UnresolvedReason::Catalog => "content-cart.catalog-error",
    }
}

fn unresolved_detail(item: &Unresolved, cx: &App) -> String {
    let reason = tr(cx, unresolved_key(item.reason));
    let Some(platform) = item.unavailable_fallback else {
        return reason.to_owned();
    };
    let source = crate::project_content::provider_label(platform.into());
    interpolate(
        tr(cx, "content-cart.fallback-unavailable"),
        &[("reason", reason), ("source", source)],
    )
}
