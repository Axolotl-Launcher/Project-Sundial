// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Recipe issue labels and the copyright dialog.

use super::*;
use axlauncher_recipe::RecipeIssueCode;
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, App, FontWeight, IntoElement, Label, Window, open_quiet_dialog, v_flex,
};

pub(super) fn issue_label(issue: &RecipeIssue, cx: &App) -> String {
    let key = match issue.code {
        RecipeIssueCode::UnsupportedType => "recipe-generator.issue.unsupported-type",
        RecipeIssueCode::InvalidBrewingJson => "recipe-generator.issue.invalid-brewing-json",
        RecipeIssueCode::InvalidResultCount => "recipe-generator.issue.invalid-result-count",
        RecipeIssueCode::MissingIngredient => "recipe-generator.issue.missing-ingredient",
        RecipeIssueCode::MissingResult => "recipe-generator.issue.missing-result",
        RecipeIssueCode::MissingTemplate => "recipe-generator.issue.missing-template",
        RecipeIssueCode::MissingBase => "recipe-generator.issue.missing-base",
        RecipeIssueCode::MissingAddition => "recipe-generator.issue.missing-addition",
        RecipeIssueCode::MissingTrimPattern => "recipe-generator.issue.missing-trim-pattern",
        RecipeIssueCode::TagInResult => "recipe-generator.issue.tag-in-result",
        RecipeIssueCode::MissingCustomItem => "recipe-generator.issue.missing-custom-item",
        RecipeIssueCode::MissingCustomTag => "recipe-generator.issue.missing-custom-tag",
        RecipeIssueCode::InvalidIdentifier => "recipe-generator.issue.invalid-identifier",
        RecipeIssueCode::TagsNotSupported => "recipe-generator.issue.tags-not-supported",
    };
    tr(cx, key).to_string()
}

/// The dialog body for copyright and attribution.
pub(super) fn open_copyright(window: &mut Window, cx: &mut App) {
    open_quiet_dialog(window, cx, |dialog, _, cx| {
        dialog
            .title(tr(cx, "recipe-generator.copyright.title"))
            .child(copyright_body(cx))
    });
}

fn copyright_body(cx: &App) -> impl IntoElement {
    let sections = [
        (
            "recipe-generator.copyright.tags-heading",
            "recipe-generator.copyright.tags-body",
        ),
        (
            "recipe-generator.copyright.textures-heading",
            "recipe-generator.copyright.textures-body",
        ),
        (
            "recipe-generator.copyright.disclaimer-heading",
            "recipe-generator.copyright.disclaimer-body",
        ),
    ];
    v_flex().gap_4().children(sections.map(|(heading, body)| {
        v_flex()
            .gap_1()
            .child(Label::new(tr(cx, heading)).font_weight(FontWeight::BOLD))
            .child(
                Label::new(tr(cx, body))
                    .text_sm()
                    .text_color(cx.theme().muted_foreground),
            )
    }))
}
