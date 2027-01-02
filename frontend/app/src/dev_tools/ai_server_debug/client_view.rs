// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_core::desktop::ai_server::ProviderAuthMode;
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, AnyElement, Button, Context, Disableable, Input, IntoElement, Label, h_flex,
    v_flex,
};

use super::AiServerDebug;
use super::client::ClientResult;
use crate::i18n::tr;

const MAX_PREVIEW_CHARS: usize = 4000;

impl AiServerDebug {
    pub(super) fn render_client(&self, cx: &Context<'_, Self>) -> AnyElement {
        let muted = cx.theme().muted_foreground;
        let mut column = v_flex()
            .gap_2()
            .child(Label::new(tr(cx, "ai-client.title")).text_sm())
            .child(
                Label::new(tr(cx, "ai-client.hint"))
                    .text_xs()
                    .text_color(muted),
            )
            .child(self.render_client_fields(cx))
            .child(self.render_client_actions(cx));
        if self.client_busy {
            column = column.child(Label::new(tr(cx, "ai-client.busy")).text_sm());
        }
        if let Some(error) = &self.client_error {
            column = column.child(
                Label::new(error.clone())
                    .text_sm()
                    .text_color(cx.theme().danger)
                    .w_full()
                    .whitespace_normal(),
            );
        }
        if let Some(result) = &self.client_result {
            column = column.child(self.render_client_result(result, cx));
        }
        column.into_any_element()
    }

    fn render_client_fields(&self, cx: &Context<'_, Self>) -> AnyElement {
        h_flex()
            .gap_2()
            .flex_wrap()
            .child(
                Input::new(&self.client_model)
                    .id("ai-client-model")
                    .aria_label(tr(cx, "ai-client.model.placeholder"))
                    .min_w_0()
                    .flex_1(),
            )
            .child(
                Input::new(&self.client_protocol)
                    .id("ai-client-protocol")
                    .aria_label(tr(cx, "ai-client.protocol.placeholder"))
                    .min_w_0()
                    .flex_1(),
            )
            .child(
                Input::new(&self.client_base_url)
                    .id("ai-client-base-url")
                    .aria_label(tr(cx, "ai-client.base-url.placeholder"))
                    .min_w_0()
                    .flex_1(),
            )
            .into_any_element()
    }

    fn render_client_actions(&self, cx: &Context<'_, Self>) -> AnyElement {
        let disabled = self.client.is_none() || self.client_busy;
        h_flex()
            .gap_2()
            .flex_wrap()
            .child(
                Input::new(&self.client_message)
                    .id("ai-client-message")
                    .aria_label(tr(cx, "ai-client.message.placeholder"))
                    .min_w_0()
                    .flex_1(),
            )
            .child(
                Button::new("ai-client-chat")
                    .label(tr(cx, "ai-client.send"))
                    .disabled(disabled)
                    .on_click(cx.listener(|view, _, _, cx| view.run_client(false, cx))),
            )
            .child(
                Button::new("ai-client-stream")
                    .label(tr(cx, "ai-client.stream"))
                    .disabled(disabled)
                    .on_click(cx.listener(|view, _, _, cx| view.run_client(true, cx))),
            )
            .into_any_element()
    }

    fn render_client_result(&self, result: &ClientResult, cx: &Context<'_, Self>) -> AnyElement {
        let muted = cx.theme().muted_foreground;
        let text = if result.text.is_empty() {
            tr(cx, "ai-client.result.empty").to_owned()
        } else {
            preview(&result.text)
        };
        v_flex()
            .gap_1()
            .child(
                Label::new(result_target_line(result, cx))
                    .text_xs()
                    .text_color(muted),
            )
            .child(
                Label::new(result_stats_line(result, cx))
                    .text_xs()
                    .text_color(muted),
            )
            .child(Label::new(text).text_sm().w_full().whitespace_normal())
            .children(result.tool_calls.iter().enumerate().map(|(index, call)| {
                Label::new(tool_call_line(call, cx))
                    .id(("ai-client-tool-call", index))
                    .text_xs()
                    .text_color(muted)
                    .into_any_element()
            }))
            .into_any_element()
    }
}

fn result_target_line(result: &ClientResult, cx: &Context<'_, AiServerDebug>) -> String {
    let target = &result.target;
    let mode = if result.streamed {
        tr(cx, "ai-client.mode.stream")
    } else {
        tr(cx, "ai-client.mode.chat")
    };
    let auth = match target.auth {
        ProviderAuthMode::Anonymous => tr(cx, "ai-server.auth.anonymous"),
        ProviderAuthMode::Credential => tr(cx, "ai-server.auth.credential"),
    };
    let protocol = target.protocol.to_string();
    crate::i18n::interpolate(
        tr(cx, "ai-client.result.target"),
        &[
            ("provider", target.provider_id.as_str()),
            ("model", target.model_id.as_str()),
            ("protocol", protocol.as_str()),
            ("url", target.url.as_str()),
            ("mode", mode),
            ("auth", auth),
        ],
    )
}

fn result_stats_line(result: &ClientResult, cx: &Context<'_, AiServerDebug>) -> String {
    let finish = result.finish_reason.to_string();
    let input = result.usage.input_tokens.to_string();
    let output = result.usage.output_tokens.to_string();
    let cached = result.usage.cached_input_tokens.to_string();
    let tools = result.tool_calls.len().to_string();
    crate::i18n::interpolate(
        tr(cx, "ai-client.result.stats"),
        &[
            ("finish", finish.as_str()),
            ("input", input.as_str()),
            ("output", output.as_str()),
            ("cached", cached.as_str()),
            ("tools", tools.as_str()),
        ],
    )
}

fn tool_call_line(
    call: &axlauncher_core::desktop::ai_client::ToolCall,
    cx: &Context<'_, AiServerDebug>,
) -> String {
    let arguments = preview(&call.arguments);
    crate::i18n::interpolate(
        tr(cx, "ai-client.result.tool"),
        &[
            ("name", call.name.as_str()),
            ("id", call.id.as_str()),
            ("arguments", arguments.as_str()),
        ],
    )
}

pub(super) fn preview(text: &str) -> String {
    let mut chars = text.chars();
    let preview: String = chars.by_ref().take(MAX_PREVIEW_CHARS).collect();
    if chars.next().is_some() {
        format!("{preview}…")
    } else {
        preview
    }
}
