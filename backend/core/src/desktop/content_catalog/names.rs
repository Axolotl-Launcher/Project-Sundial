// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::sync::Arc;

use axlauncher_content_names::NameIndex;

use super::{DataRoot, ProjectSummary};

pub(super) fn cached_names(paths: Option<&DataRoot>) -> Option<Arc<NameIndex>> {
    paths?;
    match axlauncher_content_names::embedded() {
        Ok(names) => Some(names),
        Err(error) => {
            tracing::warn!(%error, "could not load catalog names");
            None
        }
    }
}

pub(super) fn describe_project(names: &NameIndex, project: &mut ProjectSummary) {
    let Some(reference) = project.source_ref().project_ref() else {
        return;
    };
    if let Some(bilingual) = names.names(&reference) {
        project.name_zh = bilingual.zh().map(str::to_owned);
        project.name_en = bilingual.en().map(str::to_owned);
    }
}
