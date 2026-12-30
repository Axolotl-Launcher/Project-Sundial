// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! The Debug page's runtime models.dev catalog, cache and provider selection panel.

#[path = "ai_server_debug/feedback.rs"]
mod feedback;
#[path = "ai_server_debug/format.rs"]
mod format;
#[path = "ai_server_debug/refresh.rs"]
mod refresh;
#[path = "ai_server_debug/search.rs"]
mod search;
#[path = "ai_server_debug/selection.rs"]
mod selection;
#[path = "ai_server_debug/view.rs"]
mod view;
#[path = "ai_server_debug/wiring.rs"]
mod wiring;

pub(in crate::panel) use view::render_group;

use std::sync::Arc;

use axlauncher_core::desktop::DesktopRuntime;
use axlauncher_core::desktop::ai_server::{
    AiError, DesktopAiServer, ModelRecord, ProviderSummary, ServerStatus,
};
use axlauncher_core::desktop::bootstrap::DataRoot;
use axlauncher_core::desktop::events::DesktopEvents;
use axlauncher_core::desktop::settings::DownloadOptions;
use axlauncher_ui::{
    AppContext, AsyncApp, Context, Entity, InputEvent, InputState, WeakEntity, Window,
};

use crate::i18n::tr;

use self::feedback::Feedback;

const MAX_VISIBLE_PROVIDERS: usize = 24;
const MAX_VISIBLE_MODELS: usize = 40;

pub(super) struct AiServerDebug {
    client: Option<DesktopAiServer>,
    init_error: Option<String>,
    paths: Option<DataRoot>,
    options: DownloadOptions,
    runtime: DesktopRuntime,
    events: DesktopEvents,
    status: Option<ServerStatus>,
    providers: Vec<ProviderSummary>,
    providers_error: Option<String>,
    models: Vec<ModelRecord>,
    busy: Option<u64>,
    next_operation: u64,
    config_generation: u64,
    selection_generation: u64,
    refresh_lock: Arc<tokio::sync::Mutex<()>>,
    feedback: Option<Feedback>,
    selection_feedback: Option<Feedback>,
    reload_generation: u64,
    query: Entity<InputState>,
    provider_filter: Entity<InputState>,
    type_filter: Entity<InputState>,
    key_input: Entity<InputState>,
    requested_provider: Entity<InputState>,
    public_providers: Entity<InputState>,
}

impl AiServerDebug {
    pub(super) fn new(
        paths: Option<DataRoot>,
        options: DownloadOptions,
        events: DesktopEvents,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Self {
        let (client, init_error) = bind_client(paths.as_ref(), &options, &events);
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
        let key_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(tr(cx, "ai-server.key.placeholder"))
                .masked(true)
        });
        cx.subscribe_in(&key_input, window, Self::selection_enter)
            .detach();
        let requested_provider = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(tr(cx, "ai-server.requested.placeholder"))
                .default_value("anthropic".to_owned())
        });
        cx.subscribe_in(&requested_provider, window, Self::selection_enter)
            .detach();
        let public_providers = cx.new(|cx| {
            InputState::new(window, cx).placeholder(tr(cx, "ai-server.public.placeholder"))
        });
        cx.subscribe_in(&public_providers, window, Self::selection_enter)
            .detach();
        Self {
            client,
            init_error,
            paths,
            options,
            runtime: events.runtime(),
            events,
            status: None,
            providers: Vec::new(),
            providers_error: None,
            models: Vec::new(),
            busy: None,
            next_operation: 0,
            config_generation: 0,
            selection_generation: 0,
            refresh_lock: Arc::new(tokio::sync::Mutex::new(())),
            feedback: None,
            selection_feedback: None,
            reload_generation: 0,
            query,
            provider_filter,
            type_filter,
            key_input,
            requested_provider,
            public_providers,
        }
    }

    pub(in crate::panel) fn configure(
        &mut self,
        paths: Option<DataRoot>,
        options: DownloadOptions,
        cx: &mut Context<'_, Self>,
    ) {
        let (client, init_error) = bind_client(paths.as_ref(), &options, &self.events);
        self.client = client;
        self.init_error = init_error;
        self.paths = paths;
        self.options = options;
        self.status = None;
        self.providers.clear();
        self.providers_error = None;
        self.models.clear();
        self.feedback = None;
        self.selection_feedback = None;
        self.busy = None;
        self.config_generation = self.config_generation.wrapping_add(1);
        self.reload_generation = self.reload_generation.wrapping_add(1);
        self.reload_catalog(cx);
        cx.notify();
    }

    fn begin_operation(&mut self) -> Option<u64> {
        if self.busy.is_some() {
            return None;
        }
        self.next_operation = self.next_operation.wrapping_add(1);
        self.busy = Some(self.next_operation);
        Some(self.next_operation)
    }

    fn finish_operation(&mut self, generation: u64, operation: u64) -> bool {
        if generation != self.config_generation || self.busy != Some(operation) {
            return false;
        }
        self.busy = None;
        true
    }

    fn search_enter(
        &mut self,
        _: Entity<InputState>,
        event: &InputEvent,
        cx: &mut Context<'_, Self>,
    ) {
        if is_enter(event) {
            self.search(cx);
        }
    }

    fn selection_enter(
        &mut self,
        _: &Entity<InputState>,
        event: &InputEvent,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if is_enter(event) {
            self.preview_selection(window, cx);
        }
    }

    fn reload_catalog(&mut self, cx: &mut Context<'_, Self>) {
        self.reload_generation = self.reload_generation.wrapping_add(1);
        let generation = self.reload_generation;
        let Some(client) = self.client.clone() else {
            self.status = None;
            self.providers.clear();
            self.providers_error = None;
            return;
        };
        let task = cx.background_spawn(async move {
            let status = client.status();
            let providers = client.providers();
            (status, providers)
        });
        cx.spawn(async move |view, cx| {
            let reload = task.await;
            deliver_reload(view, cx, generation, reload);
        })
        .detach();
    }

    fn finish_reload(
        &mut self,
        generation: u64,
        status: ServerStatus,
        providers: Result<Vec<ProviderSummary>, AiError>,
        cx: &mut Context<'_, Self>,
    ) {
        if generation != self.reload_generation {
            return;
        }
        self.status = Some(status);
        match providers {
            Ok(providers) => {
                self.providers = providers;
                self.providers_error = None;
            }
            Err(AiError::IndexUnavailable) => {
                self.providers.clear();
                self.providers_error = None;
            }
            Err(error) => {
                self.providers.clear();
                self.providers_error = Some(error.to_string());
            }
        }
        cx.notify();
    }
}

fn deliver_reload(
    view: WeakEntity<AiServerDebug>,
    cx: &mut AsyncApp,
    generation: u64,
    (status, providers): (ServerStatus, Result<Vec<ProviderSummary>, AiError>),
) {
    view.update(cx, |this, cx| {
        this.finish_reload(generation, status, providers, cx)
    })
    .unwrap_or_else(|error| tracing::debug!(%error, "AI server snapshot reply outlived the view"));
}

fn bind_client(
    paths: Option<&DataRoot>,
    options: &DownloadOptions,
    events: &DesktopEvents,
) -> (Option<DesktopAiServer>, Option<String>) {
    let Some(paths) = paths else {
        return (None, None);
    };
    match DesktopAiServer::bind(paths, options, events) {
        Ok(client) => (Some(client), None),
        Err(error) => (None, Some(error.to_string())),
    }
}

fn is_enter(event: &InputEvent) -> bool {
    matches!(
        event,
        InputEvent::PressEnter {
            secondary: false,
            shift: false
        }
    )
}

#[cfg(test)]
#[path = "../../../../tests/frontend/app/src/dev_tools/ai_server_debug.rs"]
mod tests;
