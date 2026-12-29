// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::{Batch, MAX_DROP_FILES, Review, Row};
use crate::ui_scheduler::submit_window_reply;
use axlauncher_core::desktop::modpacks::DroppedFile;
use axlauncher_ui::{Context, ExternalPaths, Window};
use std::path::Path;

impl Batch {
    pub(super) async fn inspect(
        paths: Vec<std::path::PathBuf>,
        inspector: axlauncher_core::desktop::modpacks::ModpackClient,
    ) -> Result<Self, &'static str> {
        let mut batch = Batch::default();
        let single = paths.len() == 1;
        for path in paths {
            if batch.contains(&path) {
                continue;
            }
            let name = path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            match inspector.inspect_drop(path.clone()).await {
                Ok(DroppedFile::Pack(pack)) => batch.packs.push((path, pack)),
                Ok(DroppedFile::Resource(archive)) => batch.resources.push(Row {
                    source: path,
                    name,
                    kind: archive.unambiguous_kind(),
                    archive,
                }),
                Ok(DroppedFile::Shortcut(server)) if single => return Err(server),
                _ => batch.skipped.push((path, name)),
            }
        }
        Ok(batch)
    }
}

impl Batch {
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
        let used = self.batch.resources.len() + self.batch.packs.len() + self.batch.skipped.len();
        let mut paths_to_inspect = Vec::new();
        for path in paths.paths() {
            if !self.batch.contains(path) && !paths_to_inspect.contains(path) {
                paths_to_inspect.push(path.clone());
            }
            if paths_to_inspect.len() + used > MAX_DROP_FILES {
                return;
            }
        }
        if paths_to_inspect.is_empty() {
            return;
        }
        self.inspecting = true;
        cx.refresh_windows();
        submit_window_reply(
            &self.ui,
            "append-drop",
            Batch::inspect(paths_to_inspect, self.inspector.clone()),
            |form, result, window, cx| {
                form.inspecting = false;
                if let Ok(extra) = result {
                    form.extend(extra, window, cx);
                }
                cx.refresh_windows();
            },
            window,
            cx,
        );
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
