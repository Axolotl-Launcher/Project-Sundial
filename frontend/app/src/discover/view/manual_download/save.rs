// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Saving from the download dialog: one file through the save chooser, or
//! every file into a folder or a zip. Cancelling a chooser keeps the choices.

use std::path::PathBuf;

use axlauncher_core::desktop::content_catalog::{SaveTarget, VersionFile, save_files};
use axlauncher_ui::{Context, PathPromptOptions, Window, WindowExt};

use super::ManualDownload;
use crate::discover::download::{self, Saved};

impl ManualDownload {
    pub(super) fn save_single_release(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if let Some(files) = self.files()
            && let [file] = files.as_slice()
        {
            self.save_one(file.clone(), window, cx);
        }
    }

    pub(super) fn save_one(
        &mut self,
        file: VersionFile,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let Some(paths) = self.paths.as_ref() else {
            return;
        };
        if !self.can_save() {
            return;
        }
        let selection = cx.prompt_for_new_path(paths.identity(), file.suggested_name());
        let center = self.events.download_center();
        self.choose(
            window,
            cx,
            async move { chosen(selection.await) },
            move |path| file.download(&center, &path).map(|()| Saved::File(path)),
        );
    }

    pub(super) fn save_all(
        &mut self,
        archive: bool,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let Some(paths) = self.paths.clone() else {
            return;
        };
        if !self.can_save() {
            return;
        }
        let Some(files) = self.files() else {
            return;
        };
        let label = self.bundle_name();
        let center = self.events.download_center();
        let chooser = if archive {
            let selection = cx.prompt_for_new_path(paths.identity(), Some(&format!("{label}.zip")));
            futures::future::Either::Left(archive_choice(selection))
        } else {
            futures::future::Either::Right(folder_choice(cx.prompt_for_paths(FOLDER_PROMPT)))
        };
        self.choose(window, cx, chooser, move |target| {
            save_files(&center, &paths, &label, &files, &target).map(Saved::Bundle)
        });
    }

    /// Only the native chooser belongs to the dialog. The window owns transfer feedback.
    fn choose<T: Send + 'static>(
        &mut self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
        chooser: impl Future<Output = Result<Option<T>, String>> + 'static,
        save: impl FnOnce(T) -> download::Outcome + Send + 'static,
    ) {
        self.choosing = true;
        cx.notify();
        download::choose(chooser, window, cx, move |view, answer, window, cx| {
            view.accept_choice(answer, save, window, cx);
        });
    }

    fn accept_choice<T: Send + 'static>(
        &mut self,
        answer: Result<Option<T>, String>,
        save: impl FnOnce(T) -> download::Outcome + Send + 'static,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if let Ok(Some(target)) = answer {
            start_download(move || save(target), window, cx);
            return;
        }
        self.choosing = false;
        if let Err(error) = answer {
            download::failed(&error, window, cx);
        }
        cx.notify();
    }

    /// The task and zip name: the project and its chosen release.
    fn bundle_name(&self) -> String {
        match self.release() {
            Some(release) => format!("{}-{}", self.name, release.number),
            None => self.name.clone(),
        }
    }
}

fn start_download(
    save: impl FnOnce() -> download::Outcome + Send + 'static,
    window: &mut Window,
    cx: &mut axlauncher_ui::App,
) {
    download::submit(save, window, cx);
    window.close_dialog(cx);
}

/// The zip path the save chooser returned, when it returned one.
async fn archive_choice<E: std::fmt::Display, C: std::fmt::Display>(
    selection: impl Future<Output = Result<Result<Option<PathBuf>, E>, C>>,
) -> Result<Option<SaveTarget>, String> {
    chosen(selection.await).map(|path| path.map(SaveTarget::Archive))
}

/// The one folder the folder chooser returned, when it returned any.
async fn folder_choice<E: std::fmt::Display, C: std::fmt::Display>(
    selection: impl Future<Output = Result<Result<Option<Vec<PathBuf>>, E>, C>>,
) -> Result<Option<SaveTarget>, String> {
    chosen(selection.await).map(|folders| {
        folders
            .and_then(|mut picked| picked.pop())
            .map(SaveTarget::Folder)
    })
}

/// Picks one folder for saving every file separately.
const FOLDER_PROMPT: PathPromptOptions = PathPromptOptions {
    files: false,
    directories: true,
    multiple: false,
    prompt: None,
};

/// The chooser's answer, with a platform failure reported as text.
fn chosen<T, E: std::fmt::Display, C: std::fmt::Display>(
    answer: Result<Result<Option<T>, E>, C>,
) -> Result<Option<T>, String> {
    match answer {
        Ok(Ok(choice)) => Ok(choice),
        Ok(Err(error)) => Err(error.to_string()),
        Err(error) => Err(error.to_string()),
    }
}

#[cfg(test)]
#[path = "../../../../../../tests/frontend/app/src/discover/view/manual_download/save.rs"]
mod tests;
