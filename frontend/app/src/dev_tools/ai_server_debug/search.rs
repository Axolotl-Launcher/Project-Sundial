// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_core::desktop::ai_server::{AiError, ModelFilter, ModelRecord, ModelType};
use axlauncher_ui::{AppContext, AsyncApp, Context, WeakEntity};

use super::AiServerDebug;
use super::feedback::Feedback;
use crate::i18n::tr;

pub(super) fn search_filter(query: &str, provider: &str, model_type: &str) -> ModelFilter {
    let model_type = model_type.trim();
    ModelFilter {
        query: nonempty(query.trim()),
        provider: nonempty(provider.trim()),
        model_type: (!model_type.is_empty()).then(|| ModelType::from(model_type)),
        ..ModelFilter::default()
    }
}

impl AiServerDebug {
    pub(super) fn search(&mut self, cx: &mut Context<'_, Self>) {
        if self.busy.is_some() {
            return;
        }
        let Some(client) = self.client.clone() else {
            self.feedback = Some(Feedback::error(tr(cx, "ai-server.unavailable").into()));
            cx.notify();
            return;
        };
        let filter = {
            let query = self.query.read(cx).value();
            let provider = self.provider_filter.read(cx).value();
            let model_type = self.type_filter.read(cx).value();
            search_filter(&query, &provider, &model_type)
        };
        let Some(operation) = self.begin_operation() else {
            return;
        };
        let generation = self.config_generation;
        self.feedback = None;
        cx.notify();
        let task = cx.background_spawn(async move { client.models(&filter) });
        cx.spawn(async move |view, cx| {
            let result = task.await;
            deliver_search(view, cx, generation, operation, result);
        })
        .detach();
    }

    fn finish_search(
        &mut self,
        generation: u64,
        operation: u64,
        result: Result<Vec<ModelRecord>, AiError>,
        cx: &mut Context<'_, Self>,
    ) {
        if !self.finish_operation(generation, operation) {
            return;
        }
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
}

pub(super) fn nonempty(value: &str) -> Option<String> {
    (!value.is_empty()).then(|| value.to_owned())
}

fn deliver_search(
    view: WeakEntity<AiServerDebug>,
    cx: &mut AsyncApp,
    generation: u64,
    operation: u64,
    result: Result<Vec<ModelRecord>, AiError>,
) {
    view.update(cx, |this, cx| {
        this.finish_search(generation, operation, result, cx)
    })
    .unwrap_or_else(|error| tracing::debug!(%error, "AI server search reply outlived the view"));
}
