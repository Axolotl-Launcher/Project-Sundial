// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use axlauncher_core::desktop::recipe_generator::{self, RecipeGeneratorError};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, AnyElement, Div, Label, PageLayout, Stateful, SurfaceLevels, h_flex,
    primary_button, v_flex,
};
use std::collections::VecDeque;

struct Request {
    root: DataRoot,
    epoch: u64,
    snapshot: Option<RecipeProject>,
}

impl Request {
    fn run(self) -> Result<Option<RecipeProject>, RecipeGeneratorError> {
        match self.snapshot {
            Some(project) => recipe_generator::save(&self.root, &project).map(|()| None),
            None => recipe_generator::load(&self.root).map(Some),
        }
    }
}

#[derive(Default)]
pub(super) struct ProjectIo {
    pending: VecDeque<Request>,
    running: bool,
    epoch: u64,
}

impl ProjectIo {
    pub(super) fn invalidate(&mut self) {
        self.epoch += 1;
        self.pending.retain(|request| request.snapshot.is_some());
    }

    fn enqueue(&mut self, root: DataRoot, snapshot: Option<RecipeProject>) {
        if snapshot.is_some()
            && let Some(last) = self.pending.back_mut()
            && last.snapshot.is_some()
            && last.epoch == self.epoch
            && last.root.same_content_scope(&root)
        {
            last.snapshot = snapshot;
            return;
        }
        self.pending.push_back(Request {
            root,
            epoch: self.epoch,
            snapshot,
        });
    }

    fn complete(&mut self, epoch: u64) -> bool {
        self.running = false;
        self.epoch == epoch
    }

    fn next(&mut self) -> Option<Request> {
        if self.running {
            return None;
        }
        let request = self.pending.pop_front()?;
        self.running = true;
        Some(request)
    }
}

pub(super) fn project_error_key(
    error: &axlauncher_core::desktop::recipe_generator::RecipeGeneratorError,
) -> &'static str {
    use axlauncher_core::desktop::recipe_generator::RecipeGeneratorError;
    match error {
        RecipeGeneratorError::RefusedSchema { .. } => "recipe-generator.error.unsupported-schema",
        RecipeGeneratorError::Parse { .. } | RecipeGeneratorError::InvalidProject { .. } => {
            "recipe-generator.error.invalid-project"
        }
        RecipeGeneratorError::Write { .. } => "recipe-generator.error.save",
        _ => "recipe-generator.error.load",
    }
}

impl RecipeGenerator {
    pub(super) fn error_row(
        &self,
        message: String,
        layout: PageLayout,
        cx: &Context<'_, Self>,
    ) -> AnyElement {
        let levels = SurfaceLevels::current(cx);
        h_flex()
            .mx(layout.inset())
            .mb_2()
            .px_3()
            .py_2()
            .gap_2()
            .rounded_md()
            .border_1()
            .border_color(levels.border)
            .bg(levels.raised)
            .text_sm()
            .child(Label::new(message).text_color(cx.theme().danger))
            .into_any_element()
    }

    pub(super) fn read_only_screen(
        &self,
        error: String,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Stateful<Div> {
        let layout = PageLayout::new(window, cx);
        let mut screen = v_flex()
            .id("recipe-generator-read-error")
            .size_full()
            .justify_center()
            .gap_3()
            .child(self.error_row(error, layout, cx));
        if self.can_reset {
            screen = screen.child(
                h_flex().justify_center().px(layout.inset()).child(
                    primary_button("recipe-reset-project", false, cx)
                        .label(tr(cx, "recipe-generator.reset-project"))
                        .on_click(cx.listener(|this, _, _, cx| this.reset_project(cx))),
                ),
            );
        }
        screen
    }

    pub(super) fn load_project(&mut self, root: DataRoot, cx: &mut Context<'_, Self>) {
        self.persistence = Persistence::Loading;
        self.io.enqueue(root, None);
        self.start_io(cx);
    }

    pub(super) fn schedule_save(&mut self, cx: &mut Context<'_, Self>) {
        if matches!(self.persistence, Persistence::Ready)
            && let Some(root) = self.root.clone()
        {
            self.io.enqueue(root, Some(self.project.clone()));
            self.start_io(cx);
        }
    }

    fn start_io(&mut self, cx: &mut Context<'_, Self>) {
        let Some(request) = self.io.next() else {
            return;
        };
        let epoch = request.epoch;
        let loading = request.snapshot.is_none();
        let task = cx.background_spawn(async move { request.run() });
        let writer = (!loading).then(|| cx.entity());
        cx.spawn(async move |view, cx| {
            let result = task.await;
            view.update(cx, |this, cx| this.finish_io(epoch, loading, result, cx))
                .unwrap_or_else(|_| tracing::debug!("Recipe generator closed"));
            drop(writer);
        })
        .detach();
    }

    fn finish_io(
        &mut self,
        epoch: u64,
        loading: bool,
        result: Result<Option<RecipeProject>, RecipeGeneratorError>,
        cx: &mut Context<'_, Self>,
    ) {
        if self.io.complete(epoch) {
            self.apply_result(loading, result, cx);
        }
        self.start_io(cx);
    }

    fn apply_result(
        &mut self,
        loading: bool,
        result: Result<Option<RecipeProject>, RecipeGeneratorError>,
        cx: &mut Context<'_, Self>,
    ) {
        match result {
            Ok(Some(project)) => self.project_loaded(Ok(project), cx),
            Ok(None) => {}
            Err(error) if loading => self.project_loaded(Err(error), cx),
            Err(error) => {
                let key = project_error_key(&error);
                tracing::warn!(error_kind = key, "Recipe generator project save failed");
                self.error = Some(tr(cx, key).to_string());
                cx.notify();
            }
        }
    }
}

#[cfg(test)]
#[path = "../../../../tests/frontend/lab/src/recipe_generator/persistence.rs"]
mod tests;
