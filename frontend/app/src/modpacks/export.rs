// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! A page for choosing instance files and building an export archive.
use std::path::PathBuf;

use axlauncher_core::desktop::{
    content::DesktopContent,
    data::DataRoot,
    events::DesktopEvents,
    instance_model::Instance,
    modpacks::{ModpackClient, ModpackExportFormat, ModpackExportMetadata},
};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    AnyElement, App, CheckboxState, ClickEvent, Context, DesignIcon, DismissEvent, Div, Entity,
    EventEmitter, FocusHandle, Focusable, InputState, Render, ScrollableElement, Task, Window, div,
    library::{Tone, button},
    motion, primary_button, v_flex, workflow,
};

use crate::i18n::tr;

mod categories;
mod files;
mod load;
mod output;
mod package;
use output::Output;
pub(crate) use output::stage_key;
mod selection;

use load::{Load, RefreshNotice};
use selection::ExportDraft;

/// The services used for the export snapshot.
#[derive(Clone)]
pub(crate) struct ExportServices {
    pub(crate) content: DesktopContent,
    pub(crate) modpacks: ModpackClient,
    pub(crate) events: DesktopEvents,
    pub(crate) data: DataRoot,
}

/// A validated export after the archive destination has been chosen.
#[derive(Clone)]
pub(crate) struct ExportRequest {
    pub(crate) destination: PathBuf,
    pub(crate) instance: Instance,
    pub(crate) format: ModpackExportFormat,
    pub(crate) metadata: ModpackExportMetadata,
    pub(crate) files: Vec<String>,
}

pub(crate) struct StopExport;

impl EventEmitter<ExportRequest> for ExportPage {}
impl EventEmitter<StopExport> for ExportPage {}
impl EventEmitter<DismissEvent> for ExportPage {}
impl Focusable for ExportPage {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

/// The archive name a chosen format suggests.
pub(crate) fn suggested_name(
    metadata: &ModpackExportMetadata,
    format: ModpackExportFormat,
) -> String {
    let extension = match format {
        ModpackExportFormat::Modrinth => "mrpack",
        ModpackExportFormat::CurseForge => "zip",
    };
    format!(
        "{}-{}.{extension}",
        file_stem(&metadata.name),
        file_stem(&metadata.version)
    )
}

fn file_stem(value: &str) -> String {
    let replaced: String = value
        .trim()
        .chars()
        .map(|character| match character {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '-',
            character if character.is_control() => '-',
            character => character,
        })
        .collect();
    let trimmed = replaced.trim_matches(['.', ' ']).to_owned();
    if trimmed.is_empty() {
        "pack".to_owned()
    } else {
        trimmed
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    Categories,
    Files,
    Package,
}

pub(crate) struct ExportPage {
    focus: FocusHandle,
    output: Output,
    scroll: axlauncher_ui::ScrollHandle,
    list_scroll: axlauncher_ui::UniformListScrollHandle,
    instance: Instance,
    requirements: String,
    services: ExportServices,
    step: Step,
    load: Load,
    refresh_notice: Option<RefreshNotice>,
    draft: ExportDraft,
    folder: String,
    search: Entity<InputState>,
    selected_only: bool,
    package: package::PackageForm,
    _loading: Option<Task<()>>,
}

impl ExportPage {
    pub(crate) fn new(
        instance: Instance,
        requirements: String,
        services: ExportServices,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Self {
        let mut page = Self::idle(instance, requirements, services, window, cx);
        page.start_load(cx);
        page
    }

    fn idle(
        instance: Instance,
        requirements: String,
        services: ExportServices,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Self {
        let search =
            cx.new(|cx| InputState::new(window, cx).placeholder(tr(cx, "instance-export.search")));
        cx.subscribe(&search, Self::search_changed).detach();
        let package = package::PackageForm::new(instance.name(), window, cx);
        Self {
            focus: cx.focus_handle(),
            output: Output::Editing,
            scroll: axlauncher_ui::ScrollHandle::new(),
            list_scroll: axlauncher_ui::UniformListScrollHandle::new(),
            instance,
            requirements,
            services,
            step: Step::Categories,
            load: Load::default(),
            refresh_notice: None,
            draft: ExportDraft::default(),
            folder: String::new(),
            search,
            selected_only: false,
            package,
            _loading: None,
        }
    }

    fn search_changed(
        &mut self,
        _: Entity<InputState>,
        event: &axlauncher_ui::InputEvent,
        cx: &mut Context<'_, Self>,
    ) {
        if matches!(event, axlauncher_ui::InputEvent::Change) {
            self.reset_scroll(cx);
        }
    }

    fn body(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> AnyElement {
        if let Some(status) = self.output_body(cx) {
            return status;
        }
        let content = match (&self.load, self.step) {
            (Load::Ready(snapshot), Step::Categories) => {
                self.categories_step(&snapshot.clone(), window, cx)
            }
            (Load::Ready(snapshot), Step::Files) => {
                return self.files_step(&snapshot.clone(), window, cx);
            }
            (Load::Ready(snapshot), Step::Package) => self.package_step(&snapshot.clone(), cx),
            _ => self.loading_view(cx),
        };
        v_flex()
            .id("instance-export-body")
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .vertical_scrollbar(&self.scroll)
            .gap_3()
            .children(self.output_error(cx))
            .child(content)
            .into_any_element()
    }

    fn footer(&self, cx: &Context<'_, Self>) -> Div {
        if let Some(status) = self.output_footer(cx) {
            return status;
        }
        let back = match self.step {
            Step::Categories => workflow::dismiss(tr(cx, "modpacks.cancel"), false, cx),
            _ => button("instance-export-back", Tone::Plain, cx)
                .icon(DesignIcon::ChevronLeft)
                .label(tr(cx, "instance-export.back"))
                .on_click(cx.listener(|page, _, window, cx| {
                    page.focus.focus(window, cx);
                    page.go_back(cx)
                })),
        };
        let forward = match self.step {
            Step::Package => self.confirm_button(cx),
            _ => primary_button("instance-export-next", !self.load.is_ready(), cx)
                .icon(DesignIcon::ArrowRight)
                .label(tr(cx, "instance-export.next"))
                .debug_selector(|| "instance-export-next".into())
                .on_click(cx.listener(|page, _, window, cx| {
                    page.focus.focus(window, cx);
                    page.go_forward(cx)
                })),
        };
        let mut row = workflow::footer(cx).child(back);
        if let Load::Ready(snapshot) = &self.load {
            row = row.child(self.selection_summary(snapshot, cx));
        }
        row.child(div().flex_1()).child(forward)
    }

    fn go_back(&mut self, cx: &mut Context<'_, Self>) {
        self.output = Output::Editing;
        self.step = match self.step {
            Step::Package => Step::Files,
            Step::Files | Step::Categories => Step::Categories,
        };
        self.reset_scroll(cx);
    }

    fn go_forward(&mut self, cx: &mut Context<'_, Self>) {
        if !self.load.is_ready() {
            return;
        }
        self.step = match self.step {
            Step::Categories => Step::Files,
            Step::Files | Step::Package => Step::Package,
        };
        self.reset_scroll(cx);
    }

    fn checkbox_listener(
        cx: &Context<'_, Self>,
        apply: impl Fn(&mut Self, bool) + 'static,
    ) -> impl Fn(CheckboxState, &ClickEvent, &mut Window, &mut App) + 'static {
        let listener = cx.listener(move |page, state: &CheckboxState, _, cx| {
            apply(page, *state == CheckboxState::Checked);
            cx.notify();
        });
        move |state, _, window, cx| listener(&state, window, cx)
    }
}

impl Render for ExportPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let labels = [
            "instance-export.step-categories",
            "instance-export.step-files",
            "instance-export.step-package",
        ]
        .map(|key| tr(cx, key));
        let step = self.output.step(self.step as usize);
        let body = self.body(window, cx);
        workflow::page()
            .id("instance-export-page")
            .debug_selector(|| "instance-export-page".into())
            .track_focus(&self.focus)
            .on_key_down(
                cx.listener(|_, event: &axlauncher_ui::KeyDownEvent, _, cx| {
                    Self::escape(event, cx)
                }),
            )
            .child(workflow::header(
                self.instance.name(),
                tr(cx, "instance-export.title"),
                DesignIcon::Package,
                cx,
            ))
            .child(workflow::steps(step, labels, cx))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .overflow_hidden()
                    .child(motion::slide_pane(
                        v_flex().size_full().min_h_0().child(body),
                        "instance-export-step",
                        step,
                    )),
            )
            .child(self.footer(cx))
    }
}

impl ExportPage {
    fn escape(event: &axlauncher_ui::KeyDownEvent, cx: &mut Context<'_, Self>) {
        if event.keystroke.key == "escape" {
            cx.stop_propagation();
            cx.emit(DismissEvent);
        }
    }
}

#[cfg(test)]
#[path = "../../../../tests/frontend/app/src/modpacks/export.rs"]
mod tests;
