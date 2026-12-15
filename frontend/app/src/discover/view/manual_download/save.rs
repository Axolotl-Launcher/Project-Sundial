// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Saving from the download dialog: one file through the save chooser, or
//! every file into a folder or a zip. Cancelling a chooser keeps the choices.

use std::path::PathBuf;

use axlauncher_core::desktop::content_catalog::{SaveTarget, VersionFile, save_files};
use axlauncher_ui::{AppContext, AsyncApp, Context, PathPromptOptions, WeakEntity};

use super::{ManualDownload, SaveState};

impl ManualDownload {
    pub(super) fn save_single_release(&mut self, cx: &mut Context<'_, Self>) {
        if let Some(files) = self.files()
            && let [file] = files.as_slice()
        {
            self.save_one(file.clone(), cx);
        }
    }

    /// Saves one file through the system chooser; cancelling keeps the choices.
    pub(super) fn save_one(&mut self, file: VersionFile, cx: &mut Context<'_, Self>) {
        let Some(paths) = self.paths.as_ref() else {
            return;
        };
        if !self.can_save() {
            return;
        }
        let selection = cx.prompt_for_new_path(paths.identity(), file.suggested_name());
        let center = self.events.download_center();
        self.run_save(
            cx,
            async move { chosen(selection.await) },
            move |path| match file.download(&center, &path) {
                Ok(()) => SaveState::SavedFile(path),
                Err(error) => SaveState::Failed(error.to_string()),
            },
        );
    }

    /// Saves every file, separately into a folder or together in one zip.
    pub(super) fn save_all(&mut self, archive: bool, cx: &mut Context<'_, Self>) {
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
        self.run_save(cx, chooser, move |target| {
            match save_files(&center, &paths, &label, &files, &target) {
                Ok(report) => SaveState::Saved(report),
                Err(error) => SaveState::Failed(error.to_string()),
            }
        });
    }

    /// Waits for the system chooser, then runs `save` off the UI thread.
    /// Cancelling the chooser returns to the dialog with its choices intact.
    fn run_save<T: Send + 'static>(
        &mut self,
        cx: &mut Context<'_, Self>,
        chooser: impl Future<Output = Result<Option<T>, String>> + 'static,
        save: impl FnOnce(T) -> SaveState + Send + 'static,
    ) {
        self.set_save(SaveState::Choosing, cx);
        cx.spawn(async move |view, cx| {
            let state = Self::save_when_chosen(chooser, save, &view, cx).await;
            log_closed(view.update(cx, |view, cx| view.set_save(state, cx)));
        })
        .detach();
    }

    async fn save_when_chosen<T: Send + 'static>(
        chooser: impl Future<Output = Result<Option<T>, String>>,
        save: impl FnOnce(T) -> SaveState + Send + 'static,
        view: &WeakEntity<Self>,
        cx: &mut AsyncApp,
    ) -> SaveState {
        let target = match chooser.await {
            Ok(Some(target)) => target,
            Ok(None) => return SaveState::Idle,
            Err(error) => return SaveState::Failed(error),
        };
        log_closed(view.update(cx, Self::mark_saving));
        cx.background_spawn(async move { save(target) }).await
    }

    fn mark_saving(&mut self, cx: &mut Context<'_, Self>) {
        self.set_save(SaveState::Saving, cx);
    }

    fn set_save(&mut self, state: SaveState, cx: &mut Context<'_, Self>) {
        self.save = state;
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

fn log_closed<E: std::fmt::Display>(result: Result<(), E>) {
    if let Err(error) = result {
        tracing::debug!(%error, "a save finished after the download dialog closed");
    }
}
