// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::path::{Path, PathBuf};

use axlauncher_core::desktop::{
    events::EventView,
    instance_model::Instance,
    modpacks::{
        ModpackExportCancellation, ModpackExportError, ModpackExportProgressEvent,
        ModpackExportReply, ModpackExportRequest, ModpackExportResult, ModpackExportStage,
    },
};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    AsyncApp, Button, Context, Disableable, Div, ElementId, Entity, Label, Sizable, Task,
    WeakEntity, Window, h_flex,
};

use crate::event_subscriptions::{LatestSubscription, subscribe_latest};
use crate::i18n::{interpolate, tr};
use crate::modpacks::export::{ExportPage, ExportRequest, ExportServices, StopExport, stage_key};
use crate::panel::RootView;

pub(in crate::panel) struct ExportRun {
    page: WeakEntity<ExportPage>,
    cancellation: ModpackExportCancellation,
    stage: ModpackExportStage,
    done: usize,
    total: usize,
    _watcher: Task<()>,
}

impl RootView {
    pub(super) fn instance_export_button(
        &self,
        entry: &Instance,
        cx: &Context<'_, Self>,
    ) -> Option<Button> {
        let instance = entry.clone();
        instance.profile_id()?;
        let directory = entry.location().directory().to_path_buf();
        let busy = self.instance_files_busy(&directory);
        let id = ElementId::Name(format!("export-instance:{}", directory.display()).into());
        Some(
            Button::new(id)
                .small()
                .debug_selector(|| "instance-export-open".into())
                .label(tr(cx, "instance-export.button"))
                .accessibility_label(tr(cx, "instance-export.title"))
                .disabled(self.paths.is_none() || busy)
                .on_click(cx.listener(move |view, _, window, cx| {
                    view.open_instance_export(instance.clone(), window, cx);
                })),
        )
    }

    pub(super) fn render_instance_export(
        &self,
        entry: &Instance,
        cx: &mut Context<'_, Self>,
    ) -> Option<Div> {
        let directory = entry.location().directory().to_path_buf();
        let run = self.exports.get(&directory)?;
        let counts = (run.total > 0).then(|| format!(" {}/{}", run.done, run.total));
        let label = Label::new(format!(
            "{}{}",
            tr(cx, stage_key(run.stage)),
            counts.unwrap_or_default()
        ))
        .text_sm();
        let cancel_id = ElementId::Name(format!("export-cancel:{}", directory.display()).into());
        let cancel = Button::new(cancel_id)
            .small()
            .label(tr(cx, "instance-export.cancel"))
            .on_click(cx.listener(move |view, _, _, cx| {
                view.cancel_instance_export(&directory, cx);
            }));
        Some(h_flex().gap_2().items_center().child(label).child(cancel))
    }

    fn open_instance_export(
        &mut self,
        instance: Instance,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let Some(data) = self.paths.clone() else {
            return;
        };
        let services = ExportServices {
            content: self.content_client.bind(data.clone()),
            modpacks: self.modpacks.clone(),
            events: self.events.clone(),
            data,
        };
        let directory = instance.location().directory().to_owned();
        let id = instance.id();
        let requirements = requirements(&instance);
        let page = cx.new(|cx| ExportPage::new(instance, requirements, services, window, cx));
        cx.subscribe(&page, Self::begin_instance_export).detach();
        cx.subscribe(&page, move |view, _, _: &StopExport, cx| {
            view.cancel_instance_export(&directory, cx)
        })
        .detach();
        self.show_workflow(super::Workflow::Export(id, page), window, cx);
    }

    fn begin_instance_export(
        &mut self,
        page: Entity<ExportPage>,
        request: &ExportRequest,
        cx: &mut Context<'_, Self>,
    ) {
        let instance = request.instance.clone();
        let directory = instance.location().directory().to_path_buf();
        let Some(paths) = self.paths.clone().filter(|_| {
            !self.instance_files_busy(&directory)
                && self
                    .instances
                    .find(&directory)
                    .is_some_and(|current| current.id() == instance.id())
        }) else {
            let error = tr(cx, "instance-export.unavailable").to_owned();
            page.update(cx, |p, cx| p.failed(error, cx));
            return;
        };
        let mut cancellation = ModpackExportCancellation::default();
        let updates = subscribe_latest(
            &self.events,
            cancellation.scope(),
            "instance-export-progress",
        );
        let export_request = ModpackExportRequest::new(
            paths,
            instance,
            request.format,
            request.metadata.clone(),
            request.files.clone(),
            request.destination.clone(),
        );
        let reply = self.modpacks.export(export_request, &mut cancellation);
        let watched = directory.clone();
        let watcher = cx.spawn(async move |view, cx| {
            Self::watch_export(view, watched, updates, reply, cx).await;
        });
        self.exports.insert(
            directory,
            ExportRun {
                page: page.downgrade(),
                cancellation,
                stage: ModpackExportStage::Scanning,
                done: 0,
                total: 0,
                _watcher: watcher,
            },
        );
        cx.notify();
    }

    fn apply_instance_export_progress(
        &mut self,
        directory: &Path,
        sample: ModpackExportProgressEvent,
        cx: &mut Context<'_, Self>,
    ) {
        let Some(run) = self.exports.get_mut(directory) else {
            return;
        };
        run.stage = sample.stage;
        run.done = sample.done;
        run.total = sample.total;
        if let Some(page) = run.page.upgrade() {
            page.update(cx, |page, cx| page.progress(sample, cx));
        }
        cx.notify();
    }

    fn finish_instance_export(
        &mut self,
        directory: &Path,
        result: Result<ModpackExportResult, ModpackExportError>,
        cx: &mut Context<'_, Self>,
    ) {
        if let Some(page) = self
            .exports
            .remove(directory)
            .and_then(|run| run.page.upgrade())
        {
            page.update(cx, |page, cx| page.settle(result, cx));
            return;
        }
        match result {
            Ok(export) => self.show_operation_success(Self::export_message(&export, cx)),
            Err(error) if error.is_cancelled() => {
                self.notice = Some(tr(cx, "instance-export.cancelled").into());
            }
            Err(error) => self.show_operation_error(error.to_string()),
        }
        cx.notify();
    }

    fn cancel_instance_export(&mut self, directory: &Path, cx: &mut Context<'_, Self>) {
        if let Some(run) = self.exports.get(directory) {
            run.cancellation.cancel();
        }
        cx.notify();
    }

    async fn watch_export(
        view: WeakEntity<Self>,
        directory: PathBuf,
        mut updates: LatestSubscription<EventView<ModpackExportProgressEvent>>,
        mut reply: ModpackExportReply,
        cx: &mut AsyncApp,
    ) {
        let result = loop {
            tokio::select! {
                biased;
                result = &mut reply => break result,
                changed = updates.changed() => {
                    if !changed {
                        break reply.await;
                    }
                    if !Self::apply_export_sample(&view, &directory, updates.latest(), cx) {
                        return;
                    }
                }
            }
        };
        if !Self::apply_export_sample(&view, &directory, updates.try_latest(), cx) {
            return;
        }
        axlauncher_expected_discard::discard_expected(
            view.update(cx, |view, cx| {
                view.finish_instance_export(&directory, result, cx);
            }),
            axlauncher_expected_discard::DiscardReason::EntityGone,
        );
    }

    fn apply_export_sample(
        view: &WeakEntity<Self>,
        directory: &Path,
        event: Option<EventView<ModpackExportProgressEvent>>,
        cx: &mut AsyncApp,
    ) -> bool {
        let Some(event) = event else {
            return true;
        };
        let sample = *event.payload();
        view.update(cx, |view, cx| {
            view.apply_instance_export_progress(directory, sample, cx);
        })
        .is_ok()
    }

    fn export_message(export: &ModpackExportResult, cx: &Context<'_, Self>) -> String {
        let mut message = format!(
            "{}: {}",
            tr(cx, "instance-export.done"),
            export.path.display()
        );
        if export.warnings.is_empty() {
            return message;
        }
        tracing::warn!(
            path = %export.path.display(),
            warnings = ?export.warnings,
            "modpack export finished with warnings"
        );
        let count = export.warnings.len().to_string();
        let note = interpolate(tr(cx, "instance-export.warnings"), &[("count", &count)]);
        message.push_str(" · ");
        message.push_str(&note);
        message
    }
}

fn requirements(instance: &Instance) -> String {
    let game = instance.game();
    let minecraft = game
        .as_ref()
        .and_then(|game| game.base())
        .unwrap_or_default();
    let mut line = format!("Minecraft {minecraft}");
    if let Some(kind) = game.as_ref().and_then(|game| game.loader_kind()) {
        line.push_str(" · ");
        line.push_str(&super::loader_label(kind));
        if let Some(build) = game.as_ref().and_then(|game| game.loader_build()) {
            line.push(' ');
            line.push_str(build);
        }
    }
    line
}
