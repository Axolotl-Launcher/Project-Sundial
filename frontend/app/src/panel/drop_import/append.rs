// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::{Batch, MAX_DROP_FILES, Review, Row, SingleDrop};
use crate::ui_scheduler::submit_window_reply;
use axlauncher_core::desktop::modpacks::{DroppedFile, ModpackClient};
use axlauncher_ui::{Context, ExternalPaths, Window};
use std::path::{Path, PathBuf};

impl Batch {
    pub(super) async fn inspect(
        paths: Vec<PathBuf>,
        inspector: ModpackClient,
    ) -> Result<Self, SingleDrop> {
        let mut batch = Batch::default();
        let single = paths.len() == 1;
        for path in paths {
            batch.inspect_path(path, &inspector, single).await?;
        }
        Ok(batch)
    }

    async fn inspect_path(
        &mut self,
        path: PathBuf,
        inspector: &ModpackClient,
        single: bool,
    ) -> Result<(), SingleDrop> {
        if self.contains(&path) {
            return Ok(());
        }
        let name = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        match inspector.inspect_drop(path.clone()).await {
            Ok(DroppedFile::Pack(pack)) => self.packs.push((path, pack)),
            Ok(DroppedFile::Resource(archive)) => self.resources.push(Row {
                source: path,
                name,
                kind: archive.unambiguous_kind(),
                archive,
            }),
            Ok(DroppedFile::Shortcut(server)) if single => return Err(SingleDrop::Login(server)),
            Ok(DroppedFile::Launcher(root)) if single => return Err(SingleDrop::Launcher(root)),
            _ => self.skipped.push((path, name)),
        }
        Ok(())
    }

    fn contains(&self, path: &Path) -> bool {
        self.resources.iter().any(|row| row.source == path)
            || self.packs.iter().any(|(source, _)| source == path)
            || self.skipped.iter().any(|(source, _)| source == path)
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
            Batch::inspect(paths_to_inspect, self.inspector.clone()),
            Self::finish_append,
            window,
            cx,
        );
    }

    fn finish_append(
        &mut self,
        result: Result<Batch, SingleDrop>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.inspecting = false;
        if let Ok(extra) = result {
            self.extend(extra, window, cx);
        }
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
