// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_core::desktop::ai_server::{
    AiError, ProviderAuthMode, ProviderKeyClass, ProviderKeyInput, ProviderSelection,
};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{Context, IntoElement, Label};

use super::AiServerDebug;
use crate::i18n::tr;

pub(super) struct Feedback {
    pub(super) text: String,
    pub(super) error: bool,
}

impl Feedback {
    pub(super) fn new(text: String, error: bool) -> Self {
        Self { text, error }
    }

    pub(super) fn success(text: String) -> Self {
        Self::new(text, false)
    }

    pub(super) fn error(text: String) -> Self {
        Self::new(text, true)
    }
}

pub(super) fn parse_public_providers(value: &str) -> Vec<String> {
    value
        .split(|character: char| character == ',' || character.is_whitespace())
        .filter(|entry| !entry.is_empty())
        .map(str::to_owned)
        .collect()
}

pub(super) fn key_input(value: &str) -> ProviderKeyInput {
    ProviderKeyInput::Text(value.to_owned())
}

pub(super) fn selection_feedback(
    class: ProviderKeyClass,
    result: Result<ProviderSelection, AiError>,
    cx: &Context<'_, AiServerDebug>,
) -> Feedback {
    let class = match class {
        ProviderKeyClass::Anonymous => tr(cx, "ai-server.key.class.anonymous"),
        ProviderKeyClass::Placeholder => tr(cx, "ai-server.key.class.placeholder"),
        ProviderKeyClass::Custom => tr(cx, "ai-server.key.class.custom"),
    };
    match result {
        Ok(selection) => {
            let text = crate::i18n::interpolate(
                tr(cx, "ai-server.selection.ok"),
                &[
                    ("provider", selection.provider_id.as_str()),
                    ("name", selection.provider_name.as_str()),
                    ("auth", auth_label(selection.auth, cx)),
                    ("key", class),
                    ("fallback", fallback_label(selection.fallback, cx)),
                ],
            );
            Feedback::success(text)
        }
        Err(error) => {
            let error = error.to_string();
            Feedback::error(crate::i18n::interpolate(
                tr(cx, "ai-server.selection.failed"),
                &[("error", &error)],
            ))
        }
    }
}

fn auth_label(auth: ProviderAuthMode, cx: &Context<'_, AiServerDebug>) -> &'static str {
    match auth {
        ProviderAuthMode::Anonymous => tr(cx, "ai-server.auth.anonymous"),
        ProviderAuthMode::Credential => tr(cx, "ai-server.auth.credential"),
    }
}

fn fallback_label(fallback: bool, cx: &Context<'_, AiServerDebug>) -> &'static str {
    if fallback {
        tr(cx, "ai-server.fallback.yes")
    } else {
        tr(cx, "ai-server.fallback.no")
    }
}

pub(super) fn rendered_feedback(
    id: &'static str,
    feedback: &Feedback,
    cx: &Context<'_, AiServerDebug>,
) -> impl IntoElement + use<> {
    Label::new(feedback.text.clone())
        .id(id)
        .text_sm()
        .text_color(feedback_color(feedback.error, cx))
}

fn feedback_color(error: bool, cx: &Context<'_, AiServerDebug>) -> Hsla {
    if error {
        cx.theme().danger
    } else {
        cx.theme().success
    }
}
