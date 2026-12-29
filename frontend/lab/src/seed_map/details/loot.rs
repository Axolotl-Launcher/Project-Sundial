// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! The loot tab: one container or all of them, with item art, enchantments and copying.

use super::{Inspector, Tab, labels};
use crate::i18n::tr;
use crate::picker::{OptionLabel, Picker};
use crate::seed_map::items::Items;
use axlauncher_core::desktop::data::DataRoot;
use axlauncher_core::desktop::seed_map::structure::{
    Container,
    loot::{Loot, LootItem},
};
use axlauncher_core::desktop::seed_map::{Marker, QueryError, Renderer, World};
use axlauncher_ui::{
    App, AppContext, ClipboardItem, Context, IndexPath, SelectEvent, SelectItem, SelectState,
    Window,
};
use std::{collections::HashMap, sync::Arc};

mod filter;
mod hover;
mod locate;
mod view;
pub(in crate::seed_map) use filter::matches_item;

/// Keep a complete trial chamber warm when switching between individual and grouped loot.
const CACHE_LIMIT: usize = 256;

/// The loot tab's container choice, cache and shown result.
#[derive(Default)]
pub(super) struct LootPanel {
    select: Option<Picker<Option<u32>>>,
    filter: filter::Filter,
    cache: HashMap<u32, Loot>,
    shown: Option<Shown>,
    pub busy: bool,
    error: Option<QueryError>,
    copied: bool,
    generation: u64,
    job: Option<axlauncher_ui::Task<()>>,
    preview_job: Option<axlauncher_ui::Task<()>>,
}

impl LootPanel {
    fn remember(&mut self, results: &[(u32, Loot)]) {
        for (id, loot) in results {
            make_room(&mut self.cache, *id);
            self.cache.insert(*id, loot.clone());
        }
    }

    fn cancel_loading(&mut self) {
        self.generation += 1;
        self.job = None;
        self.busy = false;
    }

    pub(super) fn release(&mut self) {
        self.cancel_loading();
        self.preview_job = None;
        self.cache = HashMap::new();
        self.shown = None;
        self.filter.rows = Vec::new();
    }

    pub(super) fn loaded(&self) -> bool {
        self.shown.is_some()
    }
}

/// Grouped results keep one source ID per stack. Single inventories use the picker.
struct Shown {
    loot: Loot,
    sources: Vec<u32>,
}

/// Drops one cached container when a new one would exceed the cache limit.
fn make_room(cache: &mut HashMap<u32, Loot>, incoming: u32) {
    if cache.len() < CACHE_LIMIT || cache.contains_key(&incoming) {
        return;
    }
    if let Some(key) = cache.keys().next().copied() {
        cache.remove(&key);
    }
}

/// The containers to fetch, with any loot already cached for them.
struct Request {
    root: DataRoot,
    world: World,
    marker: Marker,
    missing: Vec<Container>,
    cached: Vec<(u32, Option<Loot>)>,
}

struct Reply {
    generation: u64,
    all: bool,
    results: Result<Vec<(u32, Loot)>, QueryError>,
}

async fn fetch(request: Request) -> Result<Vec<(u32, Loot)>, QueryError> {
    let renderer = Renderer::acquire(0)?;
    let fresh = renderer
        .loot_many(
            &request.root,
            request.world,
            request.marker,
            &request.missing,
        )
        .await;
    restore_order(request.cached, fresh)
}

/// Preserve the inspector's container order even when only a subset was fetched.
fn restore_order(
    cached: Vec<(u32, Option<Loot>)>,
    fresh: Vec<Result<Loot, QueryError>>,
) -> Result<Vec<(u32, Loot)>, QueryError> {
    let mut fresh = fresh.into_iter();
    cached
        .into_iter()
        .map(|(id, cached)| {
            let loot = match cached {
                Some(loot) => loot,
                None => fresh.next().ok_or(QueryError::InvalidReply)??,
            };
            Ok((id, loot))
        })
        .collect()
}

fn combine(results: &[(u32, Loot)]) -> Shown {
    let mut loot = Loot::default();
    let mut sources = Vec::new();
    for (id, result) in results {
        loot.supported |= result.supported;
        loot.truncated |= result.truncated;
        loot.estimated |= result.estimated;
        loot.items.extend(result.items.iter().cloned());
        loot.unresolved_tables
            .extend(result.unresolved_tables.iter().cloned());
        sources.extend(std::iter::repeat_n(*id, result.items.len()));
    }
    loot.unresolved_tables.sort();
    loot.unresolved_tables.dedup();
    Shown { loot, sources }
}

impl Inspector {
    fn containers(&self) -> impl Iterator<Item = &Container> {
        self.layout
            .iter()
            .flat_map(|layout| layout.insight.containers())
    }

    /// One label per container: table name, its number and position.
    pub(super) fn container_label(&self, container: &Container, cx: &App) -> String {
        let number = self
            .containers()
            .position(|known| known.id == container.id)
            .map_or(0, |index| index + 1);
        let label = container.table.as_deref().map_or_else(
            || crate::seed_map::features::container_name(container.kind, cx),
            |table| labels::table(table, cx),
        );
        let pattern = match container.y {
            Some(y) => tr(cx, "seed-map.details.named-container-3d").replace("{y}", &y.to_string()),
            None => tr(cx, "seed-map.details.named-container").to_owned(),
        };
        pattern
            .replace("{name}", label)
            .replace("{number}", &number.to_string())
            .replace("{x}", &container.x.to_string())
            .replace("{z}", &container.z.to_string())
    }

    fn container_options(&self, cx: &App) -> Vec<OptionLabel<Option<u32>>> {
        std::iter::once(OptionLabel::new(
            None,
            tr(cx, "seed-map.details.all-containers"),
        ))
        .chain(self.containers().map(|container| {
            OptionLabel::new(Some(container.id), self.container_label(container, cx))
        }))
        .collect()
    }

    pub(in crate::seed_map) fn refresh_loot_labels(
        &mut self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let Some(select) = &self.loot.select else {
            return;
        };
        let options = self.container_options(cx);
        select.update(cx, |picker, cx| picker.set_items(options, window, cx));
        self.refresh_loot_filter(window, cx);
    }

    /// The container picker is available once structure details arrive.
    pub(super) fn sync_loot_select(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if self.loot.select.is_some() || self.containers().next().is_none() {
            return;
        }
        let options = self.container_options(cx);
        let searchable = options.len() > 6;
        let row = options
            .iter()
            .position(|option| *option.value() == self.area_source)
            .unwrap_or(0);
        let select = cx.new(|cx| {
            SelectState::new(options, Some(IndexPath::new(row)), window, cx).searchable(searchable)
        });
        cx.subscribe(&select, |this, _, _: &SelectEvent<_>, cx| {
            this.load_loot(cx)
        })
        .detach();
        self.loot.select = Some(select);
        self.install_loot_filter(window, cx);
        // A source without a piece model opens its own inventory directly.
        if self.area_source.is_some() && self.tab == Tab::Loot {
            self.load_loot(cx);
        }
    }

    /// `None` selects every container.
    fn chosen_container(&self, cx: &App) -> Option<Container> {
        let id = self
            .loot
            .select
            .as_ref()?
            .read(cx)
            .selected_value()
            .copied()
            .flatten()?;
        self.containers()
            .find(|container| container.id == id)
            .cloned()
    }

    pub(super) fn open_container(
        &mut self,
        id: u32,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.set_expanded(false, cx);
        self.tab = Tab::Loot;
        self.sync_loot_select(window, cx);
        let Some(select) = &self.loot.select else {
            return;
        };
        let chosen = self
            .containers()
            .any(|container| container.id == id)
            .then_some(id);
        select.update(cx, |picker, cx| {
            picker.set_selected_value(&chosen, window, cx)
        });
        self.load_loot(cx);
    }

    /// Fetches the chosen loot off the UI thread; a newer choice discards older replies.
    pub(super) fn load_loot(&mut self, cx: &mut Context<'_, Self>) {
        self.loot.cancel_loading();
        if self.tab != Tab::Loot || self.containers().next().is_none() {
            return;
        };
        self.loot.busy = true;
        self.loot.error = None;
        self.loot.copied = false;
        self.loot.shown = None;
        let chosen = self.chosen_container(cx);
        let all = chosen.is_none();
        let wanted = chosen.map_or_else(
            || self.containers().cloned().collect(),
            |container| vec![container],
        );
        let cached = wanted
            .iter()
            .map(|container| (container.id, self.loot.cache.get(&container.id).cloned()))
            .collect::<Vec<_>>();
        let missing = wanted
            .into_iter()
            .filter(|c| !self.loot.cache.contains_key(&c.id))
            .collect::<Vec<_>>();
        let generation = self.loot.generation;
        if missing.is_empty() {
            let results = restore_order(cached, Vec::new());
            self.loot_loaded(
                Reply {
                    generation,
                    all,
                    results,
                },
                cx,
            );
            return;
        }
        let Some((root, world)) = self.source.clone() else {
            self.loot.busy = false;
            self.loot.error = Some(QueryError::Unavailable);
            cx.notify();
            return;
        };
        let request = Request {
            root,
            world,
            marker: self.marker,
            missing,
            cached,
        };
        let job = cx.background_spawn(fetch(request));
        self.loot.job = Some(cx.spawn(async move |view, cx| {
            let reply = Reply {
                generation,
                all,
                results: job.await,
            };
            view.update(cx, |panel, cx| panel.loot_loaded(reply, cx))
                .unwrap_or_else(|error| tracing::debug!(%error, "Structure inspector closed"));
        }));
        cx.notify();
    }

    fn loot_loaded(&mut self, reply: Reply, cx: &mut Context<'_, Self>) {
        let Reply {
            generation,
            all,
            results,
        } = reply;
        if generation != self.loot.generation {
            return;
        }
        self.loot.busy = false;
        cx.notify();
        let results = match results {
            Ok(results) => results,
            Err(error) => {
                self.loot.error = Some(error);
                return;
            }
        };
        self.loot.remember(&results);
        self.loot.shown = Some(if all {
            combine(&results)
        } else {
            let loot = results
                .into_iter()
                .next()
                .map(|(_, loot)| loot)
                .unwrap_or_default();
            Shown {
                loot,
                sources: vec![],
            }
        });
        self.filter_loot(cx);
    }

    fn copy_loot(&mut self, cx: &mut Context<'_, Self>) {
        let Some(shown) = &self.loot.shown else {
            return;
        };
        match serde_json::to_string_pretty(&shown.visible_loot(&self.loot.filter.rows)) {
            Ok(text) => {
                cx.write_to_clipboard(ClipboardItem::new_string(text));
                self.loot.copied = true;
            }
            Err(_) => self.loot.error = Some(QueryError::InvalidReply),
        }
        cx.notify();
    }

    pub(super) fn items(&self, cx: &App) -> Arc<Items> {
        self.inputs.items.read(cx).clone()
    }
}

#[cfg(test)]
#[path = "../../../../../tests/frontend/lab/src/seed_map/details/loot.rs"]
mod tests;
