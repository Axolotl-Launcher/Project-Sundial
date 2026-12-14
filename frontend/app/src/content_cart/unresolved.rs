// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! What the review could not resolve, each with the reason and, where one
//! exists, the source it could not fall back to.

use std::collections::BTreeSet;

use axlauncher_core::desktop::content::{ContentPlan, ProjectRef, UnresolvedReason};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    AnyElement, App, ElementId, IntoElement, checkout_card, checkout_heading, checkout_row,
    checkout_row_name, checkout_state, v_flex,
};

use super::view::{display_name, initial_icon};
use crate::i18n::{interpolate, tr};

pub(super) fn unresolved_section(plan: &ContentPlan, cx: &App) -> Option<AnyElement> {
    let mut seen = BTreeSet::new();
    let rows: Vec<_> = plan
        .unresolved()
        .iter()
        .filter_map(|item| {
            let key = unresolved_key(item.reason);
            let project = item.project.as_ref().map(ProjectRef::as_str);
            let version = item.version.as_ref().map(|version| version.as_str());
            seen.insert((key, project, version)).then(|| {
                let id = ElementId::from((
                    ElementId::from(key),
                    format!(
                        "{}:{}",
                        project.unwrap_or_default(),
                        version.unwrap_or_default()
                    ),
                ));
                let name = item
                    .project
                    .as_ref()
                    .map(|project| display_name(plan, project))
                    .or(version)
                    .unwrap_or_else(|| tr(cx, "content-cart.unknown"));
                checkout_row(
                    id,
                    initial_icon(name, cx),
                    checkout_row_name(name.to_owned(), cx),
                    unresolved_detail(item, key, cx),
                    cx,
                )
                .child(checkout_state(false, cx).size_5())
                .into_any_element()
            })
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

pub(super) fn unresolved_key(reason: UnresolvedReason) -> &'static str {
    match reason {
        UnresolvedReason::NoCompatibleVersion => "content-cart.no-compatible-version",
        UnresolvedReason::ProjectUnavailable => "content-cart.project-unavailable",
        UnresolvedReason::ManualOnly => "content-cart.manual-only",
        UnresolvedReason::Catalog => "content-cart.catalog-error",
    }
}

fn unresolved_detail(
    item: &axlauncher_core::desktop::content::Unresolved,
    key: &'static str,
    cx: &App,
) -> String {
    let reason = tr(cx, key);
    let Some(platform) = item.unavailable_fallback else {
        return reason.to_owned();
    };
    let source = crate::project_content::provider_label(platform.into());
    interpolate(
        tr(cx, "content-cart.fallback-unavailable"),
        &[("reason", reason), ("source", source)],
    )
}
