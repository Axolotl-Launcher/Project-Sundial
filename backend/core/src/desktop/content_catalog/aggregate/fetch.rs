// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::super::{bbsmc, curseforge, modrinth};
use super::{Cursor, ProjectSummary, Provider, SearchRequest, SourceFetch, SourceWindow};

pub(super) struct Catalogs {
    pub has_data_root: bool,
}

impl SourceFetch for Catalogs {
    async fn search(
        &self,
        cursor: Cursor,
        term: &str,
        request: &SearchRequest,
    ) -> Result<SourceWindow, String> {
        let term = term.to_owned();
        match cursor {
            Cursor::Modrinth(offset) if self.has_data_root => {
                modrinth::search_window(term, request, offset)
                    .await
                    .map_err(|error| error.to_string())
            }
            Cursor::Modrinth(_) => {
                Err("Set a launcher data directory before querying Modrinth.".into())
            }
            Cursor::CurseForge(page) => curseforge::search_window(term, request, page)
                .await
                .map_err(|error| error.to_string()),
            Cursor::BbsMc(offset) => bbsmc::search_window(term, request, offset).await,
        }
    }

    async fn local(
        &self,
        provider: Provider,
        ids: Vec<String>,
        request: &SearchRequest,
    ) -> Result<Vec<ProjectSummary>, String> {
        match provider {
            Provider::Modrinth => modrinth::local_projects(ids, request)
                .await
                .map_err(|error| error.to_string()),
            Provider::CurseForge => curseforge::local_projects(ids, request)
                .await
                .map_err(|error| error.to_string()),
            Provider::BbsMc => Ok(Vec::new()),
        }
    }
}
