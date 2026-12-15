// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Preserve the draft while choosing a destination or recovering from a failed export.
use super::{ExportPage, ExportRequest, Load, StopExport, suggested_name};
use crate::i18n::tr;
use axlauncher_core::desktop::modpacks::{
    ModpackExportProgressEvent, ModpackExportResult, ModpackExportStage, default_export_directory,
};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, AnyElement, Context, DesignIcon, Div, Icon, IntoElement, ProgressState,
    ScrollableElement, div,
    library::{Tone, button},
    px, quiet_progress, v_flex, workflow,
};
use axlauncher_ui::{App, Button, primary_button};
use std::path::PathBuf;

pub(super) enum Output {
    Editing,
    Selecting,
    Running(ModpackExportProgressEvent),
    Failed(String),
    Complete(ModpackExportResult),
}

impl Output {
    pub(super) fn step(&self, step: usize) -> usize {
        match self {
            Self::Editing | Self::Selecting | Self::Failed(_) => step,
            Self::Running(_) => 3,
            Self::Complete(_) => 4,
        }
    }
}

impl ExportPage {
    pub(super) fn confirm_button(&self, cx: &Context<'_, Self>) -> Button {
        primary_button(
            "instance-export-confirm",
            !self.can_submit(cx) || matches!(self.output, Output::Selecting),
            cx,
        )
        .icon(DesignIcon::Package)
        .label(tr(cx, "instance-export.confirm"))
        .debug_selector(|| "instance-export-confirm".into())
        .on_click(cx.listener(|page, _, _, cx| page.choose_destination(cx)))
    }

    fn selected_paths(&self) -> Vec<String> {
        match &self.load {
            Load::Ready(snapshot) => self.draft.selected_paths(&snapshot.files),
            _ => Vec::new(),
        }
    }

    fn can_submit(&self, cx: &App) -> bool {
        self.package.is_complete(cx)
            && matches!(&self.load, Load::Ready(snapshot) if snapshot.files.iter().any(|file|self.draft.contains(file)))
    }

    fn request(&self, destination: PathBuf, cx: &App) -> ExportRequest {
        ExportRequest {
            instance: self.instance.clone(),
            format: self.package.format,
            metadata: self.package.metadata(cx),
            files: self.selected_paths(),
            destination,
        }
    }

    fn choose_destination(&mut self, cx: &mut Context<'_, Self>) {
        if !self.can_submit(cx) || !matches!(self.output, Output::Editing | Output::Failed(_)) {
            return;
        }
        let Some(start) = default_export_directory() else {
            self.failed(tr(cx, "instance-export.path-error").into(), cx);
            return;
        };
        let suggested = suggested_name(&self.package.metadata(cx), self.package.format);
        let selection = cx.prompt_for_new_path(&start, Some(&suggested));
        self.output = Output::Selecting;
        cx.spawn(async move |page, cx| {
            let result = selection.await.ok().and_then(Result::ok);
            page.update(cx, |page, cx| page.destination_selected(result, cx))
                .unwrap_or_else(|error| tracing::debug!(%error,"Export page closed"));
        })
        .detach();
        cx.notify();
    }

    fn destination_selected(
        &mut self,
        result: Option<Option<PathBuf>>,
        cx: &mut Context<'_, Self>,
    ) {
        match result {
            None => self.failed(tr(cx, "instance-export.path-error").into(), cx),
            Some(None) => self.output = Output::Editing,
            Some(Some(path)) => {
                self.output = Output::Running(ModpackExportProgressEvent {
                    stage: ModpackExportStage::Scanning,
                    done: 0,
                    total: 0,
                });
                cx.emit(self.request(path, cx));
            }
        }
        cx.notify();
    }

    pub(crate) fn progress(
        &mut self,
        sample: ModpackExportProgressEvent,
        cx: &mut Context<'_, Self>,
    ) {
        self.output = Output::Running(sample);
        cx.notify();
    }

    pub(crate) fn settle(
        &mut self,
        result: Result<ModpackExportResult, axlauncher_core::desktop::modpacks::ModpackExportError>,
        cx: &mut Context<'_, Self>,
    ) {
        self.scroll.set_offset(axlauncher_ui::Point::default());
        self.output = match result {
            Ok(export) => Output::Complete(export),
            Err(error) if error.is_cancelled() => {
                Output::Failed(tr(cx, "instance-export.cancelled").to_owned())
            }
            Err(error) => Output::Failed(error.to_string()),
        };
        cx.notify();
    }

    pub(crate) fn failed(&mut self, error: String, cx: &mut Context<'_, Self>) {
        self.scroll.set_offset(axlauncher_ui::Point::default());
        self.output = Output::Failed(error);
        cx.notify();
    }

    pub(super) fn output_body(&self, cx: &Context<'_, Self>) -> Option<AnyElement> {
        match &self.output {
            Output::Running(sample) => Some(running(*sample, cx).into_any_element()),
            Output::Complete(result) => Some(complete(result, cx)),
            _ => None,
        }
    }

    pub(super) fn output_footer(&self, cx: &Context<'_, Self>) -> Option<Div> {
        let row = workflow::footer(cx).justify_end();
        match &self.output {
            Output::Running(_) => Some(
                row.child(
                    button("stop-export", Tone::Normal, cx)
                        .label(tr(cx, "instance-export.cancel"))
                        .icon(DesignIcon::Square)
                        .on_click(cx.listener(|_, _, _, cx| cx.emit(StopExport))),
                ),
            ),
            Output::Complete(result) => {
                let path = result.path.clone();
                let show = button("reveal-export", Tone::Normal, cx)
                    .icon(DesignIcon::FolderOpen)
                    .label(tr(cx, "content-index.reveal"))
                    .on_click(move |_, _, cx| cx.reveal_path(&path));
                Some(
                    row.child(show)
                        .child(workflow::dismiss(tr(cx, "upgrade.done"), true, cx)),
                )
            }
            Output::Selecting => Some(row.child(self.confirm_button(cx))),
            _ => None,
        }
    }

    pub(super) fn output_error(&self, cx: &axlauncher_ui::App) -> Option<Div> {
        let Output::Failed(message) = &self.output else {
            return None;
        };
        Some(
            div()
                .text_sm()
                .text_color(cx.theme().danger)
                .child(message.clone()),
        )
    }
}

fn running(sample: ModpackExportProgressEvent, cx: &axlauncher_ui::App) -> Div {
    let label = tr(cx, stage_key(sample.stage));
    let state = if sample.total == 0 {
        ProgressState::Indeterminate
    } else {
        ProgressState::Determinate(sample.done as f32 * 100. / sample.total as f32)
    };
    v_flex()
        .flex_1()
        .items_center()
        .justify_center()
        .gap_4()
        .child(
            Icon::new(DesignIcon::Package)
                .size(px(44.))
                .text_color(cx.theme().muted_foreground),
        )
        .child(label)
        .child(
            div()
                .w(px(320.))
                .child(quiet_progress("export-running", label, state, cx)),
        )
        .when(sample.total > 0, |v| {
            v.child(format!("{} / {}", sample.done, sample.total))
        })
}

fn complete(result: &ModpackExportResult, cx: &axlauncher_ui::App) -> AnyElement {
    v_flex()
        .id("export-result")
        .debug_selector(|| "export-result".into())
        .size_full()
        .overflow_y_scrollbar()
        .gap_3()
        .items_center()
        .pt_6()
        .child(
            Icon::new(DesignIcon::CircleCheck)
                .size(px(44.))
                .text_color(cx.theme().success),
        )
        .child(div().text_lg().child(tr(cx, "instance-export.done")))
        .child(
            div()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child(result.path.display().to_string()),
        )
        .child(crate::byte_size::byte_size(result.bytes))
        .children(result.warnings.iter().map(|warning| {
            div()
                .text_sm()
                .text_color(cx.theme().warning)
                .child(warning.clone())
        }))
        .into_any_element()
}

pub(crate) fn stage_key(stage: ModpackExportStage) -> &'static str {
    match stage {
        ModpackExportStage::Scanning => "instance-export.stage-scanning",
        ModpackExportStage::Identifying => "instance-export.stage-identifying",
        ModpackExportStage::Writing => "instance-export.stage-writing",
        ModpackExportStage::Finishing => "instance-export.stage-finishing",
    }
}
