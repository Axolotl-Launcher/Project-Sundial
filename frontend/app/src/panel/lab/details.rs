// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! A selected structure owns its request and view. Closing it drops late replies.

mod actions;
mod frame;
mod labels;
mod loot;
mod projection;
mod sections;
mod view;
use super::Lab;
use axlauncher_core::desktop::{
    data::DataRoot,
    seed_map::{Layout, Marker, Renderer, World},
};
use axlauncher_ui::{App, AppContext, Context, Pixels, Point, RenderImage, WeakEntity, Window};
use projection::Orbit;
use std::sync::Arc;

/// The original details panel's tabs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Tab {
    #[default]
    Overview,
    Layout,
    Loot,
}

pub(super) struct Inspector {
    owner: WeakEntity<Lab>,
    marker: Marker,
    /// Absent only in tests that never query the engine.
    source: Option<(DataRoot, World)>,
    tab: Tab,
    capabilities_open: bool,
    technical_open: bool,
    loot: loot::LootPanel,
    hover: Option<loot::Hover>,
    layout: Option<Arc<Layout>>,
    error: Option<String>,
    orbit: Orbit,
    drag: Option<(Point<Pixels>, Orbit, axlauncher_ui::MouseButton)>,
    preview: std::rc::Rc<std::cell::Cell<axlauncher_ui::Bounds<Pixels>>>,
    image: Option<Arc<RenderImage>>,
    rendering: bool,
    overlay: bool,
}

impl Lab {
    fn show_projection(
        &mut self,
        enabled: bool,
        marker: Marker,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if enabled {
            self.camera.scale = self.camera.scale.min(1.);
            self.center_on(marker.at, window, cx);
        }
    }

    /// Opens the structure inspector; the spawn point has no structure and uses the popup.
    pub(super) fn select_marker(&mut self, marker: Marker, cx: &mut Context<'_, Self>) {
        self.pin = Some(marker.at);
        self.details = None;
        self.drafting = false;
        if marker.kind == axlauncher_core::desktop::seed_map::Feature::Spawn {
            self.pick = super::popup::Pick::Spawn;
            return;
        }
        self.pick = super::popup::Pick::Feature(marker);
        self.part_focus = None;
        let (Some(root), Some(world)) = (self.root.clone(), self.world) else {
            return;
        };
        let owner = cx.weak_entity();
        let panel = cx.new(|cx| Inspector::new(owner, marker, root, world, cx));
        self.details = Some(panel);
    }
}

impl Lab {
    pub(super) fn focused_part(&self) -> Option<usize> {
        self.part_focus
    }

    /// Selects a structure from its map layout and focuses the clicked piece.
    pub(super) fn select_piece(
        &mut self,
        marker: Marker,
        index: usize,
        cx: &mut Context<'_, Self>,
    ) {
        if self.selected_marker() != Some(marker) || self.details.is_none() {
            self.select_marker(marker, cx);
        }
        self.part_focus = Some(index);
        if let Some(panel) = self.details.clone() {
            panel.update(cx, |panel, cx| panel.focus_quietly(Some(index), cx));
        }
        cx.notify();
    }
}

impl Inspector {
    fn new(
        owner: WeakEntity<Lab>,
        marker: Marker,
        root: DataRoot,
        world: World,
        cx: &mut Context<'_, Self>,
    ) -> Self {
        let (job_root, job_world) = (root.clone(), world);
        let job = cx.background_spawn(async move {
            Renderer::acquire(0)
                .map_err(|e| format!("{e:?}"))?
                .structure(&job_root, job_world, marker)
                .await
        });
        cx.spawn(async move |view, cx| {
            let result = job.await;
            view.update(cx, |panel, cx| panel.loaded(result, cx))
                .unwrap_or_else(|error| tracing::debug!(%error,"Structure inspector closed"));
        })
        .detach();
        Self::pending(owner, marker, Some((root, world)), cx)
    }

    fn pending(
        owner: WeakEntity<Lab>,
        marker: Marker,
        source: Option<(DataRoot, World)>,
        cx: &mut Context<'_, Self>,
    ) -> Self {
        cx.on_release(|panel, cx| panel.discard_image(cx)).detach();
        Self {
            owner,
            marker,
            source,
            tab: Tab::default(),
            capabilities_open: false,
            technical_open: false,
            loot: loot::LootPanel::default(),
            hover: None,
            layout: None,
            error: None,
            orbit: Orbit::default(),
            drag: None,
            preview: std::rc::Rc::default(),
            image: None,
            rendering: false,
            overlay: false,
        }
    }

    fn loaded(&mut self, result: Result<Layout, String>, cx: &mut Context<'_, Self>) {
        match result {
            Ok(layout) => self.layout = Some(Arc::new(layout)),
            Err(error) => self.error = Some(error),
        }
        self.redraw(cx);
    }

    /// Focuses one piece in the 3D view and on the map.
    pub(super) fn set_focus(&mut self, index: Option<usize>, cx: &mut Context<'_, Self>) {
        self.reset_focus(index);
        self.owner
            .update(cx, |lab, cx| {
                lab.part_focus = index;
                cx.notify();
            })
            .unwrap_or_else(|error| tracing::debug!(%error, "Map released"));
        self.redraw(cx);
    }

    /// Moves the 3D view to one piece without touching the map; the map
    /// calls this while it is itself being updated.
    fn reset_focus(&mut self, index: Option<usize>) {
        self.orbit.focus = index;
        self.orbit.cut = None;
        self.orbit.zoom = 1.;
    }

    fn focus_quietly(&mut self, index: Option<usize>, cx: &mut Context<'_, Self>) {
        self.reset_focus(index);
        cx.notify();
    }

    fn discard_image(&mut self, cx: &mut App) {
        if let Some(old) = self.image.take() {
            cx.drop_image(old, None);
        }
    }

    fn redraw(&mut self, cx: &mut Context<'_, Self>) {
        if self.overlay {
            self.owner
                .update(cx, |_, cx| cx.notify())
                .unwrap_or_else(|error| tracing::debug!(%error,"Map released"));
        }
        cx.notify();
        let Some(layout) = self.layout.clone() else {
            return;
        };
        if self.rendering || layout.parts.is_empty() {
            return;
        }
        self.rendering = true;
        let orbit = self.orbit;
        let job = cx.background_spawn(async move { projection::render(&layout, orbit) });
        cx.spawn(async move |view, cx| {
            let image = job.await;
            view.update(cx, |panel, cx| panel.present(orbit, image, cx))
                .unwrap_or_else(|error| tracing::debug!(%error,"Structure preview released"));
        })
        .detach();
    }

    fn present(&mut self, orbit: Orbit, image: Arc<RenderImage>, cx: &mut Context<'_, Self>) {
        self.discard_image(cx);
        self.image = Some(image);
        self.rendering = false;
        if self.orbit != orbit {
            self.redraw(cx);
        } else {
            cx.notify();
        }
    }

    /// Runs `edit` on the map that owns this panel.
    fn with_lab(
        &self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
        edit: impl FnOnce(&mut Lab, &mut Window, &mut Context<'_, Lab>),
    ) {
        self.owner
            .update(cx, |lab, cx| edit(lab, window, cx))
            .unwrap_or_else(|error| tracing::debug!(%error, "Map released"));
    }

    fn set_tab(&mut self, tab: Tab, cx: &mut Context<'_, Self>) {
        self.tab = tab;
        self.load_loot(cx);
        cx.notify();
    }

    fn close(&self, cx: &mut Context<'_, Self>) {
        self.owner
            .update(cx, |lab, cx| {
                lab.details = None;
                lab.pin = None;
                cx.notify();
            })
            .unwrap_or_else(|error| tracing::debug!(%error,"Map released"));
    }

    fn toggle_overlay(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.overlay = !self.overlay;
        let marker = self.marker;
        let enabled = self.overlay;
        self.owner
            .update(cx, |lab, cx| {
                lab.show_projection(enabled, marker, window, cx);
                cx.notify();
            })
            .unwrap_or_else(|error| tracing::debug!(%error,"Map released"));
        cx.notify();
    }
}

impl Inspector {
    pub(super) fn paint_plan(&self, camera: super::Camera, window: &mut Window) {
        use axlauncher_ui::{BorderStyle, Bounds, fill, outline, rgba};
        let Some(layout) = self.layout.as_ref().filter(|_| self.overlay) else {
            return;
        };
        for (index, part) in layout
            .parts
            .iter()
            .enumerate()
            .filter(|(_, p)| self.orbit.cut.is_none_or(|y| p.min[1] <= y))
        {
            let rect = Bounds::from_corners(
                camera.screen([part.min[0], part.min[2]]),
                camera.screen([part.max[0] + 1, part.max[2] + 1]),
            );
            let color = plan_color(part.portal, self.orbit.focus, index);
            window.paint_quad(fill(rect, rgba(color)));
            window.paint_quad(outline(rect, rgba(0xffffffdd), BorderStyle::default()));
        }
        for &[x, z] in &layout.chests {
            let at = camera.screen([x, z]);
            window.paint_quad(fill(
                Bounds::centered_at(
                    at,
                    axlauncher_ui::size(axlauncher_ui::px(6.), axlauncher_ui::px(6.)),
                ),
                rgba(0xffbd28ff),
            ));
        }
    }
}

fn plan_color(portal: bool, focus: Option<usize>, index: usize) -> u32 {
    match focus {
        Some(selected) if selected == index => 0xffdc4edf,
        Some(_) => 0x4ac8ff22,
        None if portal => 0xffb024c0,
        None => 0x4ac8ff60,
    }
}

#[cfg(test)]
#[path = "../../../../../tests/frontend/app/src/panel/lab/details.rs"]
mod tests;
