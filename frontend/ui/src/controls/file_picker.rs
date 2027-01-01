// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::path::{Path, PathBuf};

use crate::{App, PathPromptOptions};

pub fn choose_file(
    prompt: &'static str,
    app: &App,
) -> impl Future<Output = Result<Option<PathBuf>, String>> + use<> {
    choose_path(prompt, app, true)
}

pub fn choose_directory(
    prompt: &'static str,
    app: &App,
) -> impl Future<Output = Result<Option<PathBuf>, String>> + use<> {
    choose_path(prompt, app, false)
}

pub fn choose_save_path(
    directory: &Path,
    file_name: &str,
    app: &App,
) -> impl Future<Output = Result<Option<PathBuf>, String>> + use<> {
    let selection = app.prompt_for_new_path(directory, Some(file_name));
    async move { selection_result(selection.await) }
}

fn selection_result<T>(
    result: Result<Result<T, impl ToString>, impl ToString>,
) -> Result<T, String> {
    result
        .map_err(|error| error.to_string())?
        .map_err(|error| error.to_string())
}

fn choose_path(
    prompt: &'static str,
    app: &App,
    files: bool,
) -> impl Future<Output = Result<Option<PathBuf>, String>> + use<> {
    let selection = app.prompt_for_paths(PathPromptOptions {
        files,
        directories: !files,
        multiple: false,
        prompt: Some(prompt.into()),
    });
    async move {
        selection_result(selection.await)
            .map(|paths| paths.and_then(|paths| paths.into_iter().next()))
    }
}

#[cfg(test)]
#[path = "../../../../tests/frontend/ui/src/controls/file_picker.rs"]
mod tests;
