// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! The Debug page's runtime models.dev catalog, cache and provider selection panel.

#[path = "ai_server_debug/feedback.rs"]
mod feedback;
#[path = "ai_server_debug/format.rs"]
mod format;
#[path = "ai_server_debug/view.rs"]
mod view;
pub(in crate::panel) use view::render_group;

use axlauncher_core::desktop::ai_server::{
    AiError, AuthConfig, DesktopAiServer, ModelFilter, ModelRecord, ModelType, ProviderKeyInput,
    ProviderSummary, ServerStatus,
};
use axlauncher_core::desktop::bootstrap::DataRoot;
use axlauncher_ui::{AppContext, Context, Entity, InputEvent, InputState, Window};

use crate::i18n::tr;

const MAX_VISIBLE_PROVIDERS: usize = 24;
const MAX_VISIBLE_MODELS: usize = 40;

pub(super) struct AiServerDebug {
    client: Option<DesktopAiServer>,
    init_error: Option<String>,
    status: Option<ServerStatus>,
    providers: Vec<ProviderSummary>,
    models: Vec<ModelRecord>,
    busy: bool,
    feedback: Option<Feedback>,
    selection_feedback: Option<Feedback>,
    query: Entity<InputState>,
    provider_filter: Entity<InputState>,
    type_filter: Entity<InputState>,
    key_input: Entity<InputState>,
    requested_provider: Entity<InputState>,
    public_providers: Entity<InputState>,
}

use feedback::{Feedback, selection_feedback};

impl AiServerDebug {
    pub(super) fn new(
        paths: Option<DataRoot>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Self {
        let (client, init_error) = match paths.as_ref() {
            Some(paths) => match DesktopAiServer::bind(paths) {
                Ok(client) => (Some(client), None),
                Err(error) => (None, Some(error.to_string())),
            },
            None => (None, None),
        };
        let status = client.as_ref().map(DesktopAiServer::status);
        let providers = client
            .as_ref()
            .and_then(|client| client.providers().ok())
            .unwrap_or_default();
        let query = cx.new(|cx| {
            InputState::new(window, cx).placeholder(tr(cx, "ai-server.query.placeholder"))
        });
        cx.subscribe(&query, Self::search_enter).detach();
        let provider_filter = cx.new(|cx| {
            InputState::new(window, cx).placeholder(tr(cx, "ai-server.provider.placeholder"))
        });
        let type_filter = cx.new(|cx| {
            InputState::new(window, cx).placeholder(tr(cx, "ai-server.type.placeholder"))
        });
        let key_input = cx
            .new(|cx| InputState::new(window, cx).placeholder(tr(cx, "ai-server.key.placeholder")));
        cx.subscribe(&key_input, Self::selection_enter).detach();
        let requested_provider = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(tr(cx, "ai-server.requested.placeholder"))
                .default_value("anthropic".to_owned())
        });
        cx.subscribe(&requested_provider, Self::selection_enter)
            .detach();
        let public_providers = cx.new(|cx| {
            InputState::new(window, cx).placeholder(tr(cx, "ai-server.public.placeholder"))
        });
        cx.subscribe(&public_providers, Self::selection_enter)
            .detach();
        Self {
            client,
            init_error,
            status,
            providers,
            models: Vec::new(),
            busy: false,
            feedback: None,
            selection_feedback: None,
            query,
            provider_filter,
            type_filter,
            key_input,
            requested_provider,
            public_providers,
        }
    }

    fn search_enter(
        &mut self,
        _: Entity<InputState>,
        event: &InputEvent,
        cx: &mut Context<'_, Self>,
    ) {
        if matches!(
            event,
            InputEvent::PressEnter {
                secondary: false,
                shift: false
            }
        ) {
            self.search(cx);
        }
    }

    fn selection_enter(
        &mut self,
        _: Entity<InputState>,
        event: &InputEvent,
        cx: &mut Context<'_, Self>,
    ) {
        if matches!(
            event,
            InputEvent::PressEnter {
                secondary: false,
                shift: false
            }
        ) {
            self.preview_selection(cx);
        }
    }

    fn reload_catalog(&mut self) {
        let Some(client) = self.client.as_ref() else {
            return;
        };
        self.status = Some(client.status());
        self.providers = client.providers().unwrap_or_default();
    }

    fn search(&mut self, cx: &mut Context<'_, Self>) {
        if self.busy {
            return;
        }
        let Some(client) = self.client.clone() else {
            self.feedback = Some(Feedback::error(tr(cx, "ai-server.unavailable").into()));
            cx.notify();
            return;
        };
        let query = nonempty(self.query.read(cx).value().trim());
        let provider = nonempty(self.provider_filter.read(cx).value().trim());
        let type_text = self.type_filter.read(cx).value().trim().to_owned();
        let model_type = (!type_text.is_empty()).then(|| ModelType::from(type_text.as_str()));
        let filter = ModelFilter {
            query,
            provider,
            model_type,
            ..ModelFilter::default()
        };
        self.busy = true;
        self.feedback = None;
        cx.notify();
        let task = cx.background_spawn(async move { client.models(&filter) });
        cx.spawn(async move |view, cx| {
            let result = task.await;
            view.update(cx, |this, cx| this.finish_search(result, cx))
                .unwrap_or_else(
                    |error| tracing::debug!(%error, "AI server search reply outlived the view"),
                );
        })
        .detach();
    }

    fn finish_search(
        &mut self,
        result: Result<Vec<ModelRecord>, AiError>,
        cx: &mut Context<'_, Self>,
    ) {
        self.busy = false;
        match result {
            Ok(records) => {
                let count = records.len().to_string();
                self.models = records;
                self.feedback = Some(Feedback::success(crate::i18n::interpolate(
                    tr(cx, "ai-server.search.done"),
                    &[("count", &count)],
                )));
            }
            Err(error) => {
                self.models.clear();
                let error = error.to_string();
                self.feedback = Some(Feedback::error(crate::i18n::interpolate(
                    tr(cx, "ai-server.search.failed"),
                    &[("error", &error)],
                )));
            }
        }
        cx.notify();
    }

    fn refresh_index(&mut self, cx: &mut Context<'_, Self>) {
        if self.busy {
            return;
        }
        let Some(client) = self.client.clone() else {
            return;
        };
        self.busy = true;
        self.feedback = None;
        cx.notify();
        cx.spawn(async move |view, cx| {
            let result = client.refresh_index().await;
            view.update(cx, |this, cx| this.finish_refresh_index(result, cx))
                .unwrap_or_else(
                    |error| tracing::debug!(%error, "AI server index refresh outlived the view"),
                );
        })
        .detach();
    }

    fn finish_refresh_index(
        &mut self,
        result: Result<axlauncher_core::desktop::ai_server::IndexRefresh, AiError>,
        cx: &mut Context<'_, Self>,
    ) {
        self.busy = false;
        match result {
            Ok(report) => {
                let providers = report.providers.to_string();
                let models = report.models.to_string();
                self.feedback = Some(Feedback::success(crate::i18n::interpolate(
                    tr(cx, "ai-server.refresh.index-done"),
                    &[("providers", &providers), ("models", &models)],
                )));
            }
            Err(error) => {
                let error = error.to_string();
                self.feedback = Some(Feedback::error(crate::i18n::interpolate(
                    tr(cx, "ai-server.refresh.failed"),
                    &[("error", &error)],
                )));
            }
        }
        self.reload_catalog();
        cx.notify();
    }

    fn refresh_all(&mut self, cx: &mut Context<'_, Self>) {
        if self.busy {
            return;
        }
        let Some(client) = self.client.clone() else {
            return;
        };
        self.busy = true;
        self.feedback = None;
        cx.notify();
        cx.spawn(async move |view, cx| {
            let result = client.refresh_all().await;
            view.update(cx, |this, cx| this.finish_refresh_all(result, cx))
                .unwrap_or_else(
                    |error| tracing::debug!(%error, "AI server full refresh outlived the view"),
                );
        })
        .detach();
    }

    fn finish_refresh_all(
        &mut self,
        result: Result<axlauncher_core::desktop::ai_server::BatchReport, AiError>,
        cx: &mut Context<'_, Self>,
    ) {
        self.busy = false;
        match result {
            Ok(report) => {
                let refreshed = report.refreshed.to_string();
                let unchanged = report.unchanged.to_string();
                let failed = report.failed.len().to_string();
                let text = crate::i18n::interpolate(
                    tr(cx, "ai-server.refresh.all-done"),
                    &[
                        ("refreshed", &refreshed),
                        ("unchanged", &unchanged),
                        ("failed", &failed),
                    ],
                );
                self.feedback = Some(Feedback::new(text, !report.failed.is_empty()));
                self.models.clear();
            }
            Err(error) => {
                let error = error.to_string();
                self.feedback = Some(Feedback::error(crate::i18n::interpolate(
                    tr(cx, "ai-server.refresh.failed"),
                    &[("error", &error)],
                )));
            }
        }
        self.reload_catalog();
        cx.notify();
    }

    fn preview_selection(&mut self, cx: &mut Context<'_, Self>) {
        let Some(client) = self.client.clone() else {
            self.selection_feedback = Some(Feedback::error(tr(cx, "ai-server.unavailable").into()));
            cx.notify();
            return;
        };
        let (key, requested, config) = self.selection_inputs(cx);
        self.selection_feedback = Some(selection_feedback(&client, &key, &requested, &config, cx));
        cx.notify();
    }

    fn selection_inputs(&self, cx: &Context<'_, Self>) -> (ProviderKeyInput, String, AuthConfig) {
        let raw_key = self.key_input.read(cx).value().to_string();
        let key = if raw_key.trim().eq_ignore_ascii_case("null") {
            ProviderKeyInput::Null
        } else {
            ProviderKeyInput::Text(raw_key)
        };
        let requested = self.requested_provider.read(cx).value().trim().to_owned();
        let public_providers = self
            .public_providers
            .read(cx)
            .value()
            .split(|character: char| character == ',' || character.is_whitespace())
            .filter(|entry| !entry.is_empty())
            .map(str::to_owned)
            .collect();
        let config = AuthConfig {
            public_providers,
            custom_providers: Vec::new(),
        };
        (key, requested, config)
    }
}

fn nonempty(value: &str) -> Option<String> {
    (!value.is_empty()).then(|| value.to_owned())
}
