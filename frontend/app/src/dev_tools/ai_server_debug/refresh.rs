// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::sync::Arc;

use axlauncher_core::desktop::ai_server::{AiError, BatchReport, IndexRefresh};
use axlauncher_ui::{AppContext, AsyncApp, Context, WeakEntity};

use super::AiServerDebug;
use super::Feedback;
use crate::i18n::tr;

impl AiServerDebug {
    pub(super) fn refresh_index(&mut self, cx: &mut Context<'_, Self>) {
        let Some(client) = self.client.clone() else {
            return;
        };
        let Some(operation) = self.begin_operation() else {
            return;
        };
        let generation = self.config_generation;
        let runtime = self.runtime.clone();
        let options = self.options.clone();
        let refresh_lock = Arc::clone(&self.refresh_lock);
        self.feedback = None;
        cx.notify();
        let task = cx.background_spawn(async move {
            let _guard = refresh_lock.lock().await;
            client.refresh_index(&runtime, &options)
        });
        cx.spawn(async move |view, cx| {
            let result = task.await;
            deliver_refresh_index(view, cx, generation, operation, result);
        })
        .detach();
    }

    fn finish_refresh_index(
        &mut self,
        generation: u64,
        operation: u64,
        result: Result<IndexRefresh, AiError>,
        cx: &mut Context<'_, Self>,
    ) {
        if !self.finish_operation(generation, operation) {
            return;
        }
        match result {
            Ok(report) => {
                let providers = report.providers.to_string();
                let models = report.models.to_string();
                self.models.clear();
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
        self.reload_catalog(cx);
        cx.notify();
    }

    pub(super) fn refresh_all(&mut self, cx: &mut Context<'_, Self>) {
        let Some(client) = self.client.clone() else {
            return;
        };
        let Some(operation) = self.begin_operation() else {
            return;
        };
        let generation = self.config_generation;
        let runtime = self.runtime.clone();
        let options = self.options.clone();
        let refresh_lock = Arc::clone(&self.refresh_lock);
        self.feedback = None;
        cx.notify();
        let task = cx.background_spawn(async move {
            let _guard = refresh_lock.lock().await;
            client.refresh_all(&runtime, &options)
        });
        cx.spawn(async move |view, cx| {
            let result = task.await;
            deliver_refresh_all(view, cx, generation, operation, result);
        })
        .detach();
    }

    fn finish_refresh_all(
        &mut self,
        generation: u64,
        operation: u64,
        result: Result<BatchReport, AiError>,
        cx: &mut Context<'_, Self>,
    ) {
        if !self.finish_operation(generation, operation) {
            return;
        }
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
        self.reload_catalog(cx);
        cx.notify();
    }
}

fn deliver_refresh_index(
    view: WeakEntity<AiServerDebug>,
    cx: &mut AsyncApp,
    generation: u64,
    operation: u64,
    result: Result<IndexRefresh, AiError>,
) {
    view.update(cx, |this, cx| {
        this.finish_refresh_index(generation, operation, result, cx)
    })
    .unwrap_or_else(|error| tracing::debug!(%error, "AI server index refresh outlived the view"));
}

fn deliver_refresh_all(
    view: WeakEntity<AiServerDebug>,
    cx: &mut AsyncApp,
    generation: u64,
    operation: u64,
    result: Result<BatchReport, AiError>,
) {
    view.update(cx, |this, cx| {
        this.finish_refresh_all(generation, operation, result, cx)
    })
    .unwrap_or_else(|error| tracing::debug!(%error, "AI server full refresh outlived the view"));
}
