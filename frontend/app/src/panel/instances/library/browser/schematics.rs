// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::{Browser, Context, Entity, ResourceKind, RootView, Window, files::FileRequest};
use crate::i18n::tr;
use axlauncher_ui::PathPromptOptions;

pub(super) struct SelectKind(pub(super) Option<ResourceKind>);
impl axlauncher_ui::EventEmitter<SelectKind> for Browser {}

impl RootView {
    pub(super) fn switch_kind(
        &mut self,
        panel: &Entity<Browser>,
        request: &SelectKind,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if self.library.browser.as_ref() != Some(panel)
            || request.0 == Some(ResourceKind::Schematic)
        {
            return;
        }
        self.content_index
            .update(cx, |index, cx| index.select_kind(request.0, cx));
        self.select_section(None, window, cx);
    }
}

fn supported(paths: &[std::path::PathBuf]) -> bool {
    paths.iter().all(|path| axlauncher_lab::is_schematic(path))
}

impl Browser {
    pub(super) fn import_schematics(&self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if self.busy || !self.editable {
            return;
        }
        let invalid = tr(cx, "workshop.invalid").to_owned();
        let picker = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some(tr(cx, "library.import-schematics").into()),
        });
        cx.spawn_in(window, async move |view, cx| {
            let paths = match picker.await {
                Ok(Ok(Some(paths))) if paths.is_empty() => return,
                Ok(Ok(Some(paths))) if supported(&paths) => paths,
                Ok(Ok(Some(_))) => return Self::report_folder_error(cx, &invalid),
                Ok(Err(error)) => return Self::report_folder_error(cx, &error.to_string()),
                _ => return,
            };
            view.update(cx, |_, cx| cx.emit(FileRequest::Import(paths)))
                .unwrap_or_else(|error| tracing::debug!(%error, "Source closed"));
        })
        .detach();
    }
}
