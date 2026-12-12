// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! The configuration card's edition, version and depth pickers.

use super::{EDITIONS, ELEVATIONS, Lab, view};
use axlauncher_core::desktop::seed_map::versions;
use axlauncher_ui::prelude::*;
use axlauncher_ui::{Context, Entity, IndexPath, SelectState, Window};

impl Lab {
    pub(super) fn version_picker(
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Entity<SelectState<Vec<&'static str>>> {
        let version =
            cx.new(|cx| SelectState::new(versions(), Some(IndexPath::default()), window, cx));
        cx.subscribe(
            &version,
            |this, _, _: &axlauncher_ui::SelectEvent<Vec<&'static str>>, cx| this.generate(cx),
        )
        .detach();
        version
    }

    pub(super) fn depth_picker(
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Entity<SelectState<Vec<String>>> {
        let depth = cx.new(|cx| {
            let labels = ELEVATIONS.map(|y| view::depth_label(y, cx)).to_vec();
            SelectState::new(labels, Some(IndexPath::default()), window, cx)
        });
        cx.subscribe(&depth, Self::depth_event).detach();
        depth
    }

    pub(super) fn edition_picker(
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Entity<SelectState<Vec<String>>> {
        let edition = cx.new(|cx| {
            let labels = EDITIONS
                .map(|key| crate::i18n::tr(cx, key).to_owned())
                .to_vec();
            SelectState::new(labels, Some(IndexPath::default()), window, cx)
        });
        cx.subscribe(
            &edition,
            |this, _, _: &axlauncher_ui::SelectEvent<Vec<String>>, cx| this.generate(cx),
        )
        .detach();
        edition
    }

    pub(super) fn depth_event(
        &mut self,
        depth: Entity<SelectState<Vec<String>>>,
        _: &axlauncher_ui::SelectEvent<Vec<String>>,
        cx: &mut Context<'_, Self>,
    ) {
        let chosen = depth.read(cx).selected_value().cloned();
        let picked = ELEVATIONS
            .into_iter()
            .find(|&y| chosen.as_deref() == Some(view::depth_label(y, cx).as_str()));
        if let Some(elevation) = picked {
            self.elevation = elevation;
            self.generate(cx);
        }
    }
}
