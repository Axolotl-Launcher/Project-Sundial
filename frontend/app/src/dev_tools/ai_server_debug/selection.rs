// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_core::desktop::ai_server::{
    AiError, AuthConfig, ProviderKeyClass, ProviderKeyInput, ProviderSelection,
};
use axlauncher_ui::{AppContext, AsyncApp, Context, WeakEntity, Window};

use super::AiServerDebug;
use super::feedback::{self, selection_feedback};
use crate::i18n::tr;

impl AiServerDebug {
    pub(super) fn preview_selection(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.key_input
            .update(cx, |input, cx| input.set_value("", window, cx));
        let Some(client) = self.client.clone() else {
            let error = self
                .init_error
                .clone()
                .unwrap_or_else(|| tr(cx, "ai-server.unavailable").to_owned());
            self.selection_feedback = Some(super::Feedback::error(error));
            cx.notify();
            return;
        };
        let (key, requested, config) = self.selection_inputs(cx);
        let key_class = key.classify();
        let config_generation = self.config_generation;
        self.selection_generation = self.selection_generation.wrapping_add(1);
        let selection_generation = self.selection_generation;
        self.selection_feedback = None;
        let task =
            cx.background_spawn(async move { client.select_provider(&key, &requested, &config) });
        cx.spawn(async move |view, cx| {
            let result = task.await;
            deliver_selection(
                view,
                cx,
                config_generation,
                selection_generation,
                key_class,
                result,
            );
        })
        .detach();
        cx.notify();
    }

    fn finish_selection(
        &mut self,
        config_generation: u64,
        selection_generation: u64,
        key_class: ProviderKeyClass,
        result: Result<ProviderSelection, AiError>,
        cx: &mut Context<'_, Self>,
    ) {
        if config_generation != self.config_generation
            || selection_generation != self.selection_generation
        {
            return;
        }
        self.selection_feedback = Some(selection_feedback(key_class, result, cx));
        cx.notify();
    }

    fn selection_inputs(&self, cx: &Context<'_, Self>) -> (ProviderKeyInput, String, AuthConfig) {
        let raw_key = self.key_input.read(cx).value();
        let key = feedback::key_input(&raw_key);
        let requested = self.requested_provider.read(cx).value().trim().to_owned();
        let raw_public = self.public_providers.read(cx).value();
        let public_providers = feedback::parse_public_providers(&raw_public);
        let config = AuthConfig {
            public_providers,
            custom_providers: Vec::new(),
        };
        (key, requested, config)
    }
}

fn deliver_selection(
    view: WeakEntity<AiServerDebug>,
    cx: &mut AsyncApp,
    config_generation: u64,
    selection_generation: u64,
    key_class: ProviderKeyClass,
    result: Result<ProviderSelection, AiError>,
) {
    view.update(cx, |this, cx| {
        this.finish_selection(
            config_generation,
            selection_generation,
            key_class,
            result,
            cx,
        )
    })
    .unwrap_or_else(|error| tracing::debug!(%error, "AI server selection reply outlived the view"));
}
