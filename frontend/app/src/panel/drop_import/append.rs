// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::{Batch, MAX_DROP_FILES, Review, Row, SingleDrop, Skipped};
use crate::ui_scheduler::submit_window_reply;
use axlauncher_core::desktop::modpacks::{DroppedFile, ModpackClient};
use axlauncher_ui::{Context, ExternalPaths, Window};
use std::path::{Path, PathBuf};

impl Batch {
    pub(super) async fn inspect(
        paths: Vec<PathBuf>,
        inspector: ModpackClient,
    ) -> Result<Self, SingleDrop> {
        let [path] = paths.as_slice() else {
            return Ok(Self::additions(paths, inspector).await);
        };
        match inspector.inspect_drop(path.clone()).await {
            Ok(DroppedFile::Shortcut(server)) => Err(SingleDrop::Login(server)),
            Ok(DroppedFile::Launcher(roots)) => Err(SingleDrop::Launcher(roots)),
            file => {
                let mut batch = Self::default();
                batch.add(path.clone(), file.ok());
                Ok(batch)
            }
        }
    }

    async fn additions(paths: Vec<PathBuf>, inspector: ModpackClient) -> Self {
        let mut batch = Self::default();
        for path in paths {
            batch.inspect_addition(path, &inspector).await;
        }
        batch
    }

    async fn inspect_addition(&mut self, path: PathBuf, inspector: &ModpackClient) {
        if self.contains(&path) {
            return;
        }
        let file = inspector.inspect_drop(path.clone()).await;
        self.add(path, file.ok());
    }

    fn add(&mut self, path: PathBuf, file: Option<DroppedFile>) {
        let name = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        match file {
            Some(DroppedFile::Pack(pack)) => self.packs.push((path, pack)),
            Some(DroppedFile::Resource(archive)) => self.resources.push(Row {
                source: path,
                name,
                kind: archive.unambiguous_kind(),
                archive,
            }),
            other => self.skipped.push(Skipped {
                source: path,
                name,
                reason: if other.is_some() {
                    "drop.separate"
                } else {
                    "drop.skipped"
                },
            }),
        }
    }

    fn contains(&self, path: &Path) -> bool {
        self.resources.iter().any(|row| row.source == path)
            || self.packs.iter().any(|(source, _)| source == path)
            || self.skipped.iter().any(|item| item.source == path)
    }
}

impl Review {
    pub(super) fn append_drop(
        &mut self,
        paths: &ExternalPaths,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        cx.stop_propagation();
        if self.inspecting {
            return;
        }
        let Some(paths_to_inspect) = additional_paths(&self.batch, paths.paths()) else {
            return;
        };
        self.inspecting = true;
        cx.refresh_windows();
        submit_window_reply(
            &self.ui,
            "append-drop",
            Batch::additions(paths_to_inspect, self.inspector.clone()),
            Self::finish_append,
            window,
            cx,
        );
    }

    fn finish_append(&mut self, extra: Batch, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.inspecting = false;
        self.extend(extra, window, cx);
        cx.refresh_windows();
    }

    fn extend(&mut self, extra: Batch, window: &Window, cx: &mut Context<'_, Self>) {
        let had_world = self.needs_world();
        self.batch.resources.extend(extra.resources);
        self.batch.packs.extend(extra.packs);
        self.batch.skipped.extend(extra.skipped);
        if !had_world && self.needs_world() {
            self.load_worlds(window, cx);
        }
    }
}

fn additional_paths(batch: &Batch, paths: &[PathBuf]) -> Option<Vec<PathBuf>> {
    let used = batch.resources.len() + batch.packs.len() + batch.skipped.len();
    let mut pending = Vec::new();
    for path in paths {
        if batch.contains(path) || pending.contains(path) {
            continue;
        }
        if used + pending.len() >= MAX_DROP_FILES {
            return None;
        }
        pending.push(path.clone());
    }
    (!pending.is_empty()).then_some(pending)
}

#[cfg(test)]
#[path = "../../../../../tests/frontend/app/src/panel/drop_import/append.rs"]
mod tests;
