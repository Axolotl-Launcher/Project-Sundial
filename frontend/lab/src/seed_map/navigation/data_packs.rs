// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! File selection and lifetime of the map's current registry.

use super::{ActivePacks, Edition, Feature, SeedMap, layouts::MapLayouts, visits::Visits};
use crate::i18n::tr;
use axlauncher_core::desktop::{
    data::DataRoot,
    seed_history::SeedSource,
    seed_map::{
        add_data_pack, world_data_packs,
        world_import::{ImportedWorld, read_world},
    },
};
use axlauncher_ui::{
    App, AppContext, AsyncWindowContext, Context, Window, choose_directory, choose_file,
};
use std::path::PathBuf;

#[derive(Clone, Copy)]
pub(super) enum Input {
    Archive,
    Folder,
    World,
}

type Selection = std::pin::Pin<Box<dyn Future<Output = Result<Option<PathBuf>, String>>>>;

impl Input {
    fn choose(self, cx: &App) -> Selection {
        match self {
            Self::Archive => Box::pin(choose_file(tr(cx, "seed-map.pack.archive"), cx)),
            Self::Folder => Box::pin(choose_directory(tr(cx, "seed-map.pack.folder"), cx)),
            Self::World => Box::pin(choose_directory(tr(cx, "seed-map.pack.world"), cx)),
        }
    }
}

struct Request {
    input: Input,
    root: DataRoot,
    version: &'static str,
    large: bool,
    active: ActivePacks,
}

struct Import {
    world: Option<ImportedWorld>,
    packs: Result<ActivePacks, String>,
}

impl Request {
    async fn read(self, path: PathBuf) -> Result<Import, String> {
        if matches!(self.input, Input::World) {
            let world = read_world(&path).map_err(|error| error.to_string())?;
            let packs = world_data_packs(&self.root, &path, &world).await;
            return Ok(Import {
                world: Some(world),
                packs,
            });
        }
        let packs = add_data_pack(
            &self.root,
            self.active.as_deref(),
            path,
            self.version,
            self.large,
        )
        .await;
        Ok(Import {
            world: None,
            packs: packs.map(Some),
        })
    }

    async fn selected(
        self,
        selection: Selection,
        cx: &AsyncWindowContext,
    ) -> Result<Option<Import>, String> {
        let Some(path) = selection.await? else {
            return Ok(None);
        };
        cx.background_spawn(self.read(path)).await.map(Some)
    }
}

impl SeedMap {
    pub(super) fn import(&mut self, input: Input, window: &mut Window, cx: &mut Context<'_, Self>) {
        let (Some(root), Some(version)) = (self.root.clone(), self.version_label(cx)) else {
            return;
        };
        let request = Request {
            input,
            root,
            version,
            large: self.large_biomes(cx),
            active: self.packs.active.clone(),
        };
        let selection = input.choose(cx);
        self.packs.loading = Some(cx.spawn_in(window, async move |view, cx| {
            let result = request.selected(selection, cx).await;
            let update = view.update_in(cx, |map, window, cx| map.loaded(result, window, cx));
            update.unwrap_or_else(|error| tracing::debug!(%error, "Seed map closed"));
        }));
        cx.notify();
    }

    fn loaded(
        &mut self,
        result: Result<Option<Import>, String>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.packs.loading = None;
        window.focus(&self.focus, cx);
        cx.notify();
        let import = match result {
            Ok(Some(import)) => import,
            Ok(None) => return,
            Err(error) => {
                self.notice = Some(error);
                return;
            }
        };
        if let Some(world) = import.world {
            self.world_imported(world, import.packs, window, cx);
            return;
        }
        match import.packs {
            Ok(Some(pack))
                if self
                    .version_label(cx)
                    .is_some_and(|v| pack.matches(v, self.large_biomes(cx))) =>
            {
                self.notice = None;
                self.replace_packs(Some(pack), cx);
                self.generate(cx);
            }
            Ok(_) => self.notice = Some(tr(cx, "seed-map.pack.version").into()),
            Err(error) => {
                self.notice = Some(tr(cx, "seed-map.pack.failed").replace("{error}", &error))
            }
        }
    }

    fn world_imported(
        &mut self,
        world: ImportedWorld,
        packs: Result<ActivePacks, String>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.notice = packs
            .as_ref()
            .err()
            .map(|error| tr(cx, "seed-map.pack.world-failed").replace("{error}", error));
        self.replace_packs(packs.unwrap_or_default(), cx);
        self.seed_source = Some(SeedSource::World);
        self.seed_label = Some(world.name);
        let seed = world.seed.to_string();
        self.seed
            .update(cx, |field, cx| field.set_value(seed, window, cx));
        if let Some(version) = world.version {
            self.select_version(version, window, cx);
        }
        let edition = if world.large_biomes {
            Edition::LargeBiomes
        } else {
            Edition::Java
        };
        self.edition.update(cx, |picker, cx| {
            picker.set_selected_value(&edition, window, cx)
        });
        self.generate(cx);
    }

    pub(super) fn clear_packs(&mut self, cx: &mut Context<'_, Self>) {
        self.packs.loading = None;
        self.notice = None;
        self.replace_packs(None, cx);
        self.generate(cx);
    }

    pub(super) fn fit_packs(&mut self, cx: &mut Context<'_, Self>) {
        if let (Some(packs), Some(version)) = (&self.packs.active, self.version_label(cx))
            && !packs.matches(version, self.large_biomes(cx))
        {
            self.replace_packs(None, cx);
            self.notice = Some(tr(cx, "seed-map.pack.version").into());
        }
    }

    /// Profile-local IDs can be reused even if every World field is unchanged.
    fn replace_packs(&mut self, packs: ActivePacks, cx: &mut Context<'_, Self>) {
        if self.packs.active.is_none() && packs.is_none() {
            return;
        }
        if let Some(old) = self.packs.active.take() {
            self.highlight
                .selected
                .retain(|id| old.definition(*id).is_none());
            self.highlight.enabled &= !self.highlight.selected.is_empty();
        }
        self.layers.set(
            Feature::DataPack(0),
            packs.as_ref().is_some_and(|p| p.has_structures()),
        );
        if let Some(next) = &packs {
            self.highlight
                .selected
                .retain(|id| next.home(*id, self.dimension).is_some());
            self.highlight.enabled &= !self.highlight.selected.is_empty();
        }
        self.packs.active = packs;
        self.chrome.dismiss_panels();
        self.chrome.nearby = super::panels::Nearby {
            generation: self.chrome.nearby.generation,
            ..Default::default()
        };
        self.clear_selection();
        self.close_analysis();
        self.layouts = MapLayouts::default();
        self.visits = Visits::default();
        self.linked = None;
        self.motion = None;
        self.tiles.clear(cx);
        self.request_sharp(cx);
    }
}

#[cfg(test)]
#[path = "../../../../../tests/frontend/lab/src/seed_map/navigation/data_packs.rs"]
mod tests;
