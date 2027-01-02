// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_core::desktop::ai_server::{ModelRecord, ProviderSummary, ServerStatus};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, AnyElement, Button, Context, Disableable, ElementId, Entity, GroupBox, Hsla,
    Input, IntoElement, Label, Render, Window, h_flex, v_flex,
};

use super::feedback::Feedback;
use super::format::{features, option_number, option_price};
use super::{AiServerDebug, MAX_VISIBLE_MODELS, MAX_VISIBLE_PROVIDERS};
use crate::i18n::tr;

impl AiServerDebug {
    fn render_status(&self, cx: &Context<'_, Self>) -> AnyElement {
        let danger = cx.theme().danger;
        let mut lines = Vec::new();
        if let Some(error) = &self.init_error {
            lines.push(
                Label::new(error.clone())
                    .text_sm()
                    .text_color(danger)
                    .into_any_element(),
            );
        } else {
            lines.push(
                Label::new(self.status_text(cx))
                    .text_sm()
                    .into_any_element(),
            );
        }
        if let Some(status) = self.status.as_ref() {
            lines.extend(cache_status_lines(status, cx));
        }
        v_flex().gap_1().children(lines).into_any_element()
    }

    fn status_text(&self, cx: &Context<'_, Self>) -> String {
        if self.paths.is_none() {
            return tr(cx, "ai-server.unavailable").to_owned();
        }
        let Some(status) = self.status.as_ref() else {
            return tr(cx, "ai-server.status.loading").to_owned();
        };
        let Some(index) = status.index.as_ref() else {
            return tr(cx, "ai-server.status.no-index").to_owned();
        };
        let values = [
            ("version", index.version.to_string()),
            ("providers", index.providers.to_string()),
            ("models", index.models.to_string()),
            ("fetched", index.fetched_at.to_string()),
        ];
        crate::i18n::interpolate(
            tr(cx, "ai-server.status.index"),
            &values
                .iter()
                .map(|(key, value)| (*key, value.as_str()))
                .collect::<Vec<_>>(),
        )
    }

    fn render_controls(&self, cx: &Context<'_, Self>) -> AnyElement {
        let disabled = self.busy.is_some() || self.client.is_none();
        h_flex()
            .gap_2()
            .flex_wrap()
            .child(
                Button::new("ai-server-refresh-index")
                    .label(tr(cx, "ai-server.refresh.index"))
                    .disabled(disabled)
                    .on_click(cx.listener(|view, _, _, cx| view.refresh_index(cx))),
            )
            .child(
                Button::new("ai-server-refresh-all")
                    .label(tr(cx, "ai-server.refresh.all"))
                    .disabled(disabled)
                    .on_click(cx.listener(|view, _, _, cx| view.refresh_all(cx))),
            )
            .when(self.busy.is_some(), |row| {
                row.child(
                    Label::new(tr(cx, "ai-server.busy"))
                        .text_sm()
                        .text_color(cx.theme().muted_foreground),
                )
            })
            .into_any_element()
    }

    fn render_providers(&self, cx: &Context<'_, Self>) -> AnyElement {
        if let Some(error) = &self.providers_error {
            let values = [("error", error.as_str())];
            let text = crate::i18n::interpolate(tr(cx, "ai-server.providers.failed"), &values);
            return v_flex()
                .gap_1()
                .child(Label::new(tr(cx, "ai-server.providers.title")).text_sm())
                .child(Label::new(text).text_xs().text_color(cx.theme().danger))
                .into_any_element();
        }
        let rows = self
            .providers
            .iter()
            .take(MAX_VISIBLE_PROVIDERS)
            .map(|provider| provider_row(provider, cx))
            .collect();
        section_list(
            cx,
            "ai-server.providers.title",
            "ai-server.providers.empty",
            rows,
            None,
        )
    }

    fn render_models(&self, cx: &Context<'_, Self>) -> AnyElement {
        let total = self.models.len();
        let shown = total.min(MAX_VISIBLE_MODELS);
        let rows = self
            .models
            .iter()
            .take(MAX_VISIBLE_MODELS)
            .map(|record| model_row(record, cx))
            .collect();
        let note = (total > shown).then(|| {
            let shown = shown.to_string();
            let total = total.to_string();
            crate::i18n::interpolate(
                tr(cx, "ai-server.models.preview"),
                &[("shown", shown.as_str()), ("total", total.as_str())],
            )
        });
        section_list(
            cx,
            "ai-server.models.title",
            "ai-server.models.empty",
            rows,
            note,
        )
    }

    fn render_search(&self, cx: &Context<'_, Self>) -> AnyElement {
        let muted = cx.theme().muted_foreground;
        let disabled = self.busy.is_some() || self.client.is_none();
        v_flex()
            .gap_2()
            .child(
                h_flex()
                    .gap_2()
                    .flex_wrap()
                    .child(
                        Input::new(&self.query)
                            .id("ai-server-query")
                            .aria_label(tr(cx, "ai-server.query.placeholder"))
                            .min_w_0()
                            .flex_1(),
                    )
                    .child(
                        Input::new(&self.provider_filter)
                            .id("ai-server-provider-filter")
                            .aria_label(tr(cx, "ai-server.provider.placeholder"))
                            .min_w_0()
                            .flex_1(),
                    )
                    .child(
                        Input::new(&self.type_filter)
                            .id("ai-server-type-filter")
                            .aria_label(tr(cx, "ai-server.type.placeholder"))
                            .min_w_0()
                            .flex_1(),
                    )
                    .child(
                        Button::new("ai-server-search")
                            .label(tr(cx, "ai-server.search"))
                            .disabled(disabled)
                            .on_click(cx.listener(|view, _, _, cx| view.search(cx))),
                    ),
            )
            .child(
                Label::new(tr(cx, "ai-server.search.hint"))
                    .text_xs()
                    .text_color(muted),
            )
            .into_any_element()
    }

    fn render_selection(&self, cx: &Context<'_, Self>) -> AnyElement {
        let muted = cx.theme().muted_foreground;
        v_flex()
            .id("ai-server-selection")
            .gap_2()
            .child(Label::new(tr(cx, "ai-server.selection.title")).text_sm())
            .child(
                h_flex()
                    .gap_2()
                    .flex_wrap()
                    .child(
                        Input::new(&self.key_input)
                            .id("ai-server-key")
                            .aria_label(tr(cx, "ai-server.key.placeholder"))
                            .min_w_0()
                            .flex_1(),
                    )
                    .child(
                        Input::new(&self.requested_provider)
                            .id("ai-server-requested-provider")
                            .aria_label(tr(cx, "ai-server.requested.placeholder"))
                            .min_w_0()
                            .flex_1(),
                    )
                    .child(
                        Input::new(&self.public_providers)
                            .id("ai-server-public-providers")
                            .aria_label(tr(cx, "ai-server.public.placeholder"))
                            .min_w_0()
                            .flex_1(),
                    )
                    .child(
                        Button::new("ai-server-preview-selection")
                            .label(tr(cx, "ai-server.selection.preview"))
                            .disabled(self.client.is_none())
                            .on_click(cx.listener(|view, _, window, cx| {
                                view.preview_selection(window, cx)
                            })),
                    ),
            )
            .child(
                Label::new(tr(cx, "ai-server.selection.hint"))
                    .text_xs()
                    .text_color(muted),
            )
            .when_some(self.selection_feedback.as_ref(), |column, feedback| {
                column.child(rendered_feedback(feedback, cx))
            })
            .into_any_element()
    }
}

pub(in crate::panel) fn render_group(
    debug: Entity<AiServerDebug>,
    cx: &Context<'_, crate::panel::RootView>,
) -> AnyElement {
    let muted = cx.theme().muted_foreground;
    GroupBox::new()
        .id("ai-server-debug")
        .title(
            Label::new(tr(cx, "navigation.ai-server-debug"))
                .text_sm()
                .text_color(muted),
        )
        .child(debug)
        .into_any_element()
}

impl Render for AiServerDebug {
    fn render(&mut self, _: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        v_flex()
            .gap_3()
            .child(self.render_status(cx))
            .child(self.render_controls(cx))
            .when_some(self.feedback.as_ref(), |column, feedback| {
                column.child(rendered_feedback(feedback, cx))
            })
            .child(
                Label::new(tr(cx, "ai-server.attribution"))
                    .text_xs()
                    .text_color(muted),
            )
            .child(self.render_providers(cx))
            .child(self.render_search(cx))
            .child(self.render_models(cx))
            .child(self.render_selection(cx))
            .child(self.render_client(cx))
    }
}

fn cache_status_lines(status: &ServerStatus, cx: &Context<'_, AiServerDebug>) -> Vec<AnyElement> {
    let muted = cx.theme().muted_foreground;
    let values = [
        ("cached", status.cached_providers.to_string()),
        ("stale", status.stale_providers.to_string()),
        ("cached-models", status.cached_models.to_string()),
        ("total", status.total_providers.to_string()),
        ("total-models", status.total_models.to_string()),
    ];
    let line = crate::i18n::interpolate(
        tr(cx, "ai-server.status.cache"),
        &values
            .iter()
            .map(|(key, value)| (*key, value.as_str()))
            .collect::<Vec<_>>(),
    );
    let mut lines = vec![
        Label::new(line)
            .text_xs()
            .text_color(muted)
            .into_any_element(),
    ];
    if let Some(error) = &status.cache_error {
        lines.push(
            Label::new(error.clone())
                .text_xs()
                .text_color(cx.theme().danger)
                .into_any_element(),
        );
    }
    lines
}

fn provider_row(provider: &ProviderSummary, cx: &Context<'_, AiServerDebug>) -> Label {
    let state = tr(
        cx,
        match (provider.cached, provider.stale) {
            (true, true) => "ai-server.state.stale",
            (true, false) => "ai-server.state.cached",
            _ => "ai-server.state.missing",
        },
    );
    let count = provider.model_count.unwrap_or(0).to_string();
    let text = crate::i18n::interpolate(
        tr(cx, "ai-server.provider.row"),
        &[
            ("id", provider.id.as_str()),
            ("name", provider.name.as_str()),
            ("count", &count),
            ("state", state),
        ],
    );
    Label::new(text)
        .text_xs()
        .text_color(cx.theme().muted_foreground)
}

fn model_row(record: &ModelRecord, cx: &Context<'_, AiServerDebug>) -> Label {
    let model = &record.model;
    let text = crate::i18n::interpolate(
        tr(cx, "ai-server.model.row"),
        &[
            ("provider", record.provider_id.as_str()),
            ("id", model.id.as_str()),
            ("name", model.name.as_str()),
            ("kind", model.model_type.as_str()),
            ("context", &option_number(model.limit.context)),
            ("output", &option_number(model.limit.output)),
            ("input", &option_price(model.cost.input)),
            ("price-output", &option_price(model.cost.output)),
            ("features", &features(model)),
        ],
    );
    Label::new(text)
        .text_xs()
        .text_color(cx.theme().muted_foreground)
}

fn section_list(
    cx: &Context<'_, AiServerDebug>,
    title: &'static str,
    empty: &'static str,
    rows: Vec<Label>,
    note: Option<String>,
) -> AnyElement {
    let muted = cx.theme().muted_foreground;
    let rows = rows
        .into_iter()
        .enumerate()
        .map(|(index, label)| label.id(ElementId::named_usize("catalog-row", index)));
    v_flex()
        .id(title)
        .gap_1()
        .child(Label::new(tr(cx, title)).text_sm())
        .when(rows.len() == 0, |column| {
            column.child(Label::new(tr(cx, empty)).text_xs().text_color(muted))
        })
        .child(v_flex().gap_1().children(rows))
        .when_some(note, |column, note| {
            column.child(Label::new(note).text_xs().text_color(muted))
        })
        .into_any_element()
}

fn rendered_feedback(
    feedback: &Feedback,
    cx: &Context<'_, AiServerDebug>,
) -> impl IntoElement + use<> {
    Label::new(feedback.text.clone())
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
