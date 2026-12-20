// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! One profile texture feeds the navigation portrait and the independent fitting room.
mod armor;
mod capes;
mod center;
mod collection;
mod gallery;
mod model;
mod portraits;
mod projection;
mod retained;
mod stage;
mod texture;
mod view;

use std::sync::Arc;
use std::time::Instant;

use super::AccountsPanel;
use axlauncher_core::desktop::{
    accounts::AccountKey,
    player_skin::{SavedSkin, SkinRequest},
};
use axlauncher_ui::{App, AppContext, Context, Entity, Pixels, Point, RenderImage, Task};
use model::Equipment;
pub(super) use portraits::Portraits;
use projection::Orbit;
use texture::Skin;

#[derive(Default, Clone, Copy, PartialEq, Eq)]
enum Section {
    #[default]
    Skins,
    Armor,
}

pub(super) struct Appearance {
    capes: capes::Capes,
    slot: usize,
    equipment: Arc<Equipment>,
    library: collection::Library,
    section: Section,
    key: Option<AccountKey>,
    head: Option<Arc<RenderImage>>,
    lookup: Option<Task<()>>,
    lookup_failed: bool,
    studio: Entity<Studio>,
}

impl Appearance {
    pub(super) fn new(cx: &mut App) -> Self {
        Self {
            capes: capes::Capes::default(),
            slot: 0,
            equipment: Arc::default(),
            library: collection::Library::default(),
            section: Section::default(),
            key: None,
            head: None,
            lookup: None,
            lookup_failed: false,
            studio: cx.new(Studio::new),
        }
    }

    pub(super) fn release(&mut self, cx: &mut App) {
        self.discard_head(cx);
        self.library.clear(cx);
        self.capes.clear(cx);
    }

    fn discard_head(&mut self, cx: &mut App) {
        if let Some(old) = self.head.take() {
            cx.drop_image(old, None);
        }
    }

    pub(super) fn reset(&mut self, cx: &mut App) {
        self.lookup = None;
        self.lookup_failed = false;
        self.key = None;
        self.library.clear(cx);
        self.capes.clear(cx);
        Arc::make_mut(&mut self.equipment).cape = model::Cape::Profile;
        self.discard_head(cx);
        self.studio.update(cx, |studio, cx| {
            studio.wear(self.equipment.clone(), cx);
            studio.profile(None, Arc::new(Skin::fallback(None)), true, cx)
        });
    }
}

impl AccountsPanel {
    fn section(&mut self, section: Section, cx: &mut Context<'_, Self>) {
        self.appearance.section = section;
        if section == Section::Skins {
            self.load_capes(cx);
        }
        cx.notify();
    }

    fn sync_armor(&self, cx: &mut Context<'_, Self>) {
        self.appearance.studio.update(cx, |studio, cx| {
            studio.wear(self.appearance.equipment.clone(), cx);
        });
        cx.notify();
    }

    pub(in crate::panel) fn head(&self) -> Option<Arc<RenderImage>> {
        self.appearance.head.clone()
    }

    pub(in crate::panel) fn show_studio(&mut self, visible: bool, cx: &mut Context<'_, Self>) {
        if visible && self.appearance.section == Section::Skins {
            self.load_capes(cx);
        }
        self.appearance
            .studio
            .update(cx, |studio, cx| studio.show(visible, cx));
    }

    pub(super) fn appearance_changed(&mut self, cx: &mut Context<'_, Self>) {
        let key = self
            .snapshot
            .as_ref()
            .and_then(|snapshot| snapshot.selected_key());
        self.sync_library(key, cx);
        if self.appearance.key == key {
            return;
        }
        self.appearance.lookup = None;
        self.appearance.capes.clear(cx);
        Arc::make_mut(&mut self.appearance.equipment).cape = model::Cape::Profile;
        self.sync_armor(cx);
        self.appearance.key = key;
        self.appearance.lookup_failed = false;
        self.install_skin(self.local_skin(key), true, cx);
        self.refresh_appearance(cx);
        if self.appearance.section == Section::Skins && self.appearance.studio.read(cx).visible {
            self.load_capes(cx);
        }
    }

    pub(super) fn refresh_appearance(&mut self, cx: &mut Context<'_, Self>) {
        let Some(key) = self.appearance.key else {
            return;
        };
        let Some(request) = self.selected().and_then(SkinRequest::for_account) else {
            return;
        };
        self.appearance.lookup_failed = false;
        let runtime = self.events.runtime();
        let job =
            cx.background_spawn(async move { Skin::online(request.load(&runtime)?, key.id()) });
        self.appearance.lookup = Some(cx.spawn(async move |view, cx| {
            let result = job.await;
            view.update(cx, |panel, cx| panel.finish_lookup(key, result, cx))
                .unwrap_or_else(|error| tracing::debug!(%error, "Account view closed"));
        }));
        cx.notify();
    }

    fn finish_lookup(
        &mut self,
        key: AccountKey,
        result: Result<Skin, &'static str>,
        cx: &mut Context<'_, Self>,
    ) {
        if self.appearance.key != Some(key) {
            return;
        }
        self.appearance.lookup = None;
        self.appearance.lookup_failed = result.is_err();
        match result {
            Ok(skin) => self.install_skin(skin, false, cx),
            Err(error) => {
                tracing::debug!(error, "Using default player texture");
                cx.notify();
            }
        }
    }

    pub(super) fn skin_edit_finished(&mut self, cx: &mut Context<'_, Self>) {
        use collection::Pending;
        match self.appearance.library.finish(self.error.is_none()) {
            Some(Pending::Cape) => self.appearance.capes.commit(),
            Some(Pending::Applied(skin)) => {
                self.appearance.lookup = None;
                self.install_skin(skin, true, cx);
            }
            Some(Pending::Imported(png)) => {
                self.preview(self.appearance.library.find_saved(&png), None, cx);
            }
            Some(Pending::LibraryOnly) | None => (),
        }
    }

    fn install_skin(&mut self, skin: Skin, changed: bool, cx: &mut Context<'_, Self>) {
        self.appearance.discard_head(cx);
        self.appearance.library.mark_worn(&skin);
        self.appearance.head = self.selected().map(|_| skin.head());
        let name = self.selected().map(|account| account.name().to_owned());
        self.appearance.studio.update(cx, |studio, cx| {
            studio.profile(name, Arc::new(skin), changed, cx)
        });
        cx.notify();
    }
}

struct Studio {
    name: Option<String>,
    account: Arc<Skin>,
    skin: Arc<Skin>,
    preview_name: Option<String>,
    equipment: Arc<Equipment>,
    turn: Option<stage::Turn>,
    orbit: Orbit,
    drag: Option<(Point<Pixels>, Orbit)>,
    image: Option<Arc<RenderImage>>,
    preview_renderer: retained::Preview,
    render_task: Option<Task<()>>,
    wake: Option<Task<()>>,
    visible: bool,
    clock: Instant,
    time: f32,
    dirty: bool,
}

impl Studio {
    fn new(cx: &mut Context<'_, Self>) -> Self {
        cx.on_release(|studio, cx| studio.discard_frame(cx))
            .detach();
        let skin = Arc::new(Skin::fallback(None));
        Self {
            name: None,
            account: skin.clone(),
            skin,
            preview_name: None,
            equipment: Arc::default(),
            turn: None,
            orbit: Orbit::default(),
            drag: None,
            image: None,
            preview_renderer: retained::Preview::default(),
            render_task: None,
            wake: None,
            visible: false,
            clock: Instant::now(),
            time: 0.,
            dirty: false,
        }
    }

    fn wear(&mut self, equipment: Arc<Equipment>, cx: &mut Context<'_, Self>) {
        self.equipment = equipment;
        self.redraw(cx);
    }

    fn arm_model(&self) -> Option<bool> {
        (self.skin.pixels.height() == 64).then_some(self.skin.slim)
    }

    fn save_applied(&self) -> Result<SavedSkin, String> {
        self.account.saved(self.name.clone().unwrap_or_default())
    }

    fn preview_changed(&self) -> bool {
        self.preview_name.is_some()
            && (self.skin.slim != self.account.slim || self.skin.pixels != self.account.pixels)
    }

    fn cancel_preview(&mut self, cx: &mut Context<'_, Self>) {
        self.preview_name = None;
        self.skin = self.account.clone();
        self.redraw(cx);
    }

    fn preview(&mut self, name: Option<String>, mut skin: Skin, cx: &mut Context<'_, Self>) {
        skin.cape.clone_from(&self.account.cape);
        self.preview_name = name;
        self.skin = Arc::new(skin);
        self.redraw(cx);
    }

    fn to_apply(&self, reset: bool, key: AccountKey) -> Result<(Skin, Option<SavedSkin>), String> {
        let mut next = if reset {
            Skin::fallback(Some(key.id()))
        } else {
            (*self.skin).clone()
        };
        next.cape.clone_from(&self.account.cape);
        let skin = (!reset)
            .then(|| next.saved(self.preview_name.clone().unwrap_or_default()))
            .transpose()?;
        Ok((next, skin))
    }

    fn profile(
        &mut self,
        name: Option<String>,
        skin: Arc<Skin>,
        changed: bool,
        cx: &mut Context<'_, Self>,
    ) {
        self.name = name;
        self.account = skin;
        if changed || self.preview_name.is_none() {
            self.preview_name = None;
            self.skin = self.account.clone();
            self.discard_frame(cx);
            self.render_task = None;
        } else {
            Arc::make_mut(&mut self.skin)
                .cape
                .clone_from(&self.account.cape);
        }
        self.redraw(cx);
    }

    fn show(&mut self, visible: bool, cx: &mut Context<'_, Self>) {
        self.visible = visible;
        self.drag = None;
        if visible {
            self.clock = Instant::now();
            self.redraw(cx);
        } else {
            self.wake = None;
            self.render_task = None;
            self.preview_renderer = retained::Preview::default();
            self.discard_frame(cx);
        }
    }

    fn discard_frame(&mut self, cx: &mut App) {
        if let Some(frame) = self.image.take() {
            axlauncher_ui::defer_drop_image(frame, cx);
        }
    }

    fn redraw(&mut self, cx: &mut Context<'_, Self>) {
        cx.notify();
        if !self.visible {
            return;
        }
        if self.render_task.is_some() {
            self.dirty = true;
            return;
        }
        self.frame(cx);
    }
}

#[cfg(test)]
#[path = "../../../../../tests/frontend/app/src/panel/accounts/studio.rs"]
mod tests;
