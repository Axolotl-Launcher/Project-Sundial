// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::{Batch, Row, SingleDrop, Skipped};
use axlauncher_core::desktop::modpacks::{DroppedFile, ModpackClient};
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
            other => self.skipped.push(Skipped {
                source: path,
                name,
                reason: if other.is_ok() {
                    "drop.separate"
                } else {
                    "drop.skipped"
                },
            }),
        }
        Ok(())
    }

    fn contains(&self, path: &Path) -> bool {
        self.resources.iter().any(|row| row.source == path)
            || self.packs.iter().any(|(source, _)| source == path)
            || self.skipped.iter().any(|item| item.source == path)
    }
}
