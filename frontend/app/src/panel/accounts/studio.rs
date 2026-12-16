// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! One profile texture feeds the navigation portrait and the independent fitting room.
mod armor;
mod model;
mod projection;
mod stage;
mod texture;
mod view;

use std::sync::Arc;
use std::time::{Duration, Instant};

use super::AccountsPanel;
use axlauncher_core::desktop::{accounts::AccountKey, player_skin::SkinRequest};
use axlauncher_ui::{
    AnyElement, App, AppContext, Context, Entity, IntoElement, Pixels, Point, RenderImage, Task,
};
use model::Equipment;
use projection::Orbit;
use texture::Skin;

pub(super) struct Appearance {
    key: Option<AccountKey>,
    head: Option<Arc<RenderImage>>,
    lookup: Option<Task<()>>,
    studio: Entity<Studio>,
}

impl Appearance {
    pub(super) fn new(cx: &mut App) -> Self {
        Self {
            key: None,
            head: None,
            lookup: None,
            studio: cx.new(Studio::new),
        }
    }

    pub(super) fn discard_head(&mut self, cx: &mut App) {
        if let Some(old) = self.head.take() {
            cx.drop_image(old, None);
        }
    }

    pub(super) fn reset(&mut self, cx: &mut App) {
        self.lookup = None;
        self.key = None;
        self.discard_head(cx);
        self.studio.update(cx, |studio, cx| {
            studio.profile(None, Arc::new(Skin::fallback(None)), true, cx)
        });
    }
}

impl AccountsPanel {
    pub(in crate::panel) fn head(&self) -> Option<Arc<RenderImage>> {
        self.appearance.head.clone()
    }

    pub(in crate::panel) fn studio(&self) -> AnyElement {
        self.appearance.studio.clone().into_any_element()
    }

    pub(in crate::panel) fn show_studio(&self, visible: bool, cx: &mut App) {
        self.appearance
            .studio
            .update(cx, |studio, cx| studio.show(visible, cx));
    }

    pub(super) fn appearance_changed(&mut self, cx: &mut Context<'_, Self>) {
        let key = self
            .snapshot
            .as_ref()
            .and_then(|snapshot| snapshot.selected_key());
        if self.appearance.key == key {
            return;
        }
        self.appearance.lookup = None;
        self.appearance.key = key;
        self.install_skin(Skin::fallback(key.map(AccountKey::id)), true, cx);
        self.refresh_appearance(cx);
    }

    pub(super) fn refresh_appearance(&mut self, cx: &mut Context<'_, Self>) {
        let Some(key) = self.appearance.key else {
            return;
        };
        let Some(request) = self.selected().and_then(SkinRequest::for_account) else {
            return;
        };
        let runtime = self.events.runtime();
        let job =
            cx.background_spawn(async move { Skin::online(request.load(&runtime)?, key.id()) });
        self.appearance.lookup = Some(cx.spawn(async move |view, cx| {
            let result = job.await;
            view.update(cx, |panel, cx| panel.finish_lookup(key, result, cx))
                .unwrap_or_else(|error| tracing::debug!(%error, "Account view closed"));
        }));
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
        match result {
            Ok(skin) => self.install_skin(skin, false, cx),
            Err(error) => tracing::debug!(error, "Using default player texture"),
        }
    }

    fn install_skin(&mut self, skin: Skin, changed: bool, cx: &mut Context<'_, Self>) {
        self.appearance.discard_head(cx);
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
    preset: Option<&'static str>,
    equipment: Arc<Equipment>,
    slot: usize,
    orbit: Orbit,
    drag: Option<(Point<Pixels>, Orbit)>,
    image: Option<Arc<RenderImage>>,
    render_task: Option<Task<()>>,
    wake: Option<Task<()>>,
    visible: bool,
    paused: bool,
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
            preset: None,
            equipment: Arc::default(),
            slot: 0,
            orbit: Orbit::default(),
            drag: None,
            image: None,
            render_task: None,
            wake: None,
            visible: false,
            paused: false,
            clock: Instant::now(),
            time: 0.,
            dirty: false,
        }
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
        if changed || self.preset.is_none() {
            self.preset = None;
            self.skin = self.account.clone();
            self.discard_frame(cx);
            self.render_task = None;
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
            self.discard_frame(cx);
        }
    }

    fn discard_frame(&mut self, cx: &mut App) {
        if let Some(frame) = self.image.take() {
            cx.drop_image(frame, None);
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

    fn frame(&mut self, cx: &mut Context<'_, Self>) {
        self.wake = None;
        self.dirty = false;
        let skin = self.skin.clone();
        let equipment = self.equipment.clone();
        let orbit = self.orbit;
        let animated = !self.paused && !cx.reduce_motion();
        if animated {
            self.time += self.clock.elapsed().as_secs_f32().min(0.1);
        }
        self.clock = Instant::now();
        let time = self.time;
        let job = cx.background_spawn(async move {
            texture::display(model::render(&skin, &equipment, orbit, time))
        });
        self.render_task = Some(cx.spawn(async move |view, cx| {
            let image = job.await;
            view.update(cx, |studio, cx| studio.present(image, animated, cx))
                .unwrap_or_else(|error| tracing::debug!(%error, "Preview closed"));
        }));
    }

    fn present(&mut self, image: Arc<RenderImage>, animated: bool, cx: &mut Context<'_, Self>) {
        self.discard_frame(cx);
        self.image = Some(image);
        self.render_task = None;
        cx.notify();
        if self.dirty {
            self.frame(cx);
            return;
        }
        if !animated {
            return;
        }
        let delay = cx.background_executor().timer(Duration::from_millis(40));
        self.wake = Some(cx.spawn(async move |view, cx| {
            delay.await;
            view.update(cx, |studio, cx| studio.redraw(cx))
                .unwrap_or_else(|error| tracing::debug!(%error, "Preview closed"));
        }));
    }
}

#[cfg(test)]
#[path = "../../../../../tests/frontend/app/src/panel/accounts/studio.rs"]
mod tests;
