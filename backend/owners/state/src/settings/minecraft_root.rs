// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MinecraftRoot {
    id: Uuid,
    path: PathBuf,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    excluded_folders: Arc<BTreeSet<String>>,
}

impl MinecraftRoot {
    // no-trace: constructs an in-memory registration before the locations transaction commits.
    pub fn new(path: PathBuf) -> Self {
        Self {
            id: Uuid::new_v4(),
            path,
            excluded_folders: Arc::default(),
        }
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    // no-trace: in-memory membership lookup during discovery and import review.
    pub fn includes(&self, folder: &str) -> bool {
        !self.excluded_folders.contains(folder)
    }

    // no-trace: validates an in-memory scan and builds a registration inside the settings transaction.
    pub fn from_selection(
        path: PathBuf,
        previous: Option<&Self>,
        folders: BTreeMap<String, bool>,
        selected: &BTreeSet<String>,
    ) -> io::Result<Self> {
        if selected.is_empty() || selected.iter().any(|name| folders.get(name) != Some(&true)) {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let Some(previous) = previous else {
            let excluded = folders
                .into_keys()
                .filter(|name| !selected.contains(name))
                .collect();
            return Ok(Self {
                excluded_folders: Arc::new(excluded),
                ..Self::new(path)
            });
        };
        if previous.path != path || selected.iter().any(|name| previous.includes(name)) {
            return Err(io::ErrorKind::AlreadyExists.into());
        }
        let mut root = previous.clone();
        Arc::make_mut(&mut root.excluded_folders).retain(|name| !selected.contains(name));
        Ok(root)
    }

    // no-trace: copies registration metadata when rebasing portable paths.
    pub(crate) fn with_path(&self, path: PathBuf) -> Self {
        Self {
            path,
            ..self.clone()
        }
    }
}
