// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Bind a Quick Play command to the instance and save directory that supplied the row.

use std::path::{Path, PathBuf};

use axlauncher_core::desktop::{
    instance_model::{Instance, InstanceId},
    launching::quick::{self, Destination},
};
use axlauncher_ui::{
    Anchor, AnyElement, App, Button, Context, DesignIcon, Disableable, ElementId, QuietMenu,
    QuietMenuItem, Styled, WeakEntity, Window, WindowExt, library, px, quiet_dropdown,
};

use super::super::{RootView, recent::version_text};
use crate::i18n::tr;

struct Source {
    id: InstanceId,
    directory: PathBuf,
    working: PathBuf,
}

impl Source {
    fn new(entry: &Instance) -> Self {
        Self {
            id: entry.id(),
            directory: entry.location().directory().to_owned(),
            working: entry.location().working_directory().to_owned(),
        }
    }

    fn resolve<'a>(
        &self,
        instances: &'a crate::panel::instances::InstancesState,
    ) -> Option<&'a Instance> {
        let entry = instances.find(&self.directory)?;
        (self.id == entry.id() && self.working == entry.location().working_directory())
            .then_some(entry)
    }
}

impl RootView {
    pub(in crate::panel::home) fn quick_button(
        &self,
        instance: &Instance,
        target: Destination,
        busy: bool,
        cx: &Context<'_, Self>,
    ) -> Button {
        let reason = if busy {
            Some("home.world-busy")
        } else if !quick::supported(instance) {
            Some("home.old-game")
        } else if self.launch_block(instance, cx).is_some() {
            Some("home.game-busy")
        } else {
            None
        };
        let (action, tone) = if target.folder().is_some() {
            ("home.enter", library::Tone::Primary)
        } else {
            ("home.join", library::Tone::Strong)
        };
        let source = Source::new(instance);
        let button = library::button("quick-play", tone, cx);
        let button = if target.folder().is_some() {
            button.min_w(px(92.))
        } else {
            button
        };
        button
            .icon(DesignIcon::Play)
            .label(tr(cx, action))
            .rounded_full()
            .tooltip(tr(cx, reason.unwrap_or(action)))
            .disabled(reason.is_some())
            .on_click(cx.listener(move |view, _, window, cx| {
                view.start_quick(&source, target.clone(), window, cx);
            }))
    }

    pub(super) fn shared_world_button(
        &self,
        instance: &Instance,
        target: Destination,
        busy: bool,
        cx: &Context<'_, Self>,
    ) -> AnyElement {
        let root = instance.location().working_directory().to_owned();
        let view = cx.weak_entity();
        let button = library::button("choose-world-instance", library::Tone::Strong, cx)
            .icon(DesignIcon::ChevronDown)
            .label(tr(cx, "home.choose-instance"))
            .tooltip(tr(
                cx,
                if busy {
                    "home.world-busy"
                } else {
                    "home.choose-instance"
                },
            ));
        quiet_dropdown(button, Anchor::TopRight, busy, move |menu, window, cx| {
            let menu = menu
                .min_w(px(288.))
                .max_h(window.viewport_size().height * 0.55)
                .scrollable(true);
            Self::world_instances(menu, &root, &target, &view, cx)
        })
    }

    fn world_instances(
        mut menu: QuietMenu,
        root: &Path,
        target: &Destination,
        view: &WeakEntity<Self>,
        cx: &App,
    ) -> QuietMenu {
        let Some(panel) = view.upgrade() else {
            return menu;
        };
        let panel = panel.read(cx);
        for entry in panel
            .instances
            .entries()
            .filter(|e| e.location().working_directory() == root)
        {
            menu = menu.item(panel.world_instance_item(entry, target.clone(), view, cx));
        }
        menu
    }

    fn world_instance_item(
        &self,
        entry: &Instance,
        destination: Destination,
        view: &WeakEntity<Self>,
        cx: &App,
    ) -> QuietMenuItem {
        let source = Source::new(entry);
        let directory = entry.location().directory();
        QuietMenuItem::new(entry.name().to_owned())
            .id(ElementId::Name(
                format!("world-instance:{}", directory.display()).into(),
            ))
            .artwork(Self::instance_picker_art(view.clone(), entry))
            .subtitle(version_text(entry, cx))
            .disabled(!quick::supported(entry) || self.instance_files_busy(directory))
            .on_click(Self::tile_handler(
                view.clone(),
                move |panel, window, cx| {
                    panel.start_quick(&source, destination.clone(), window, cx);
                },
            ))
    }

    fn start_quick(
        &mut self,
        source: &Source,
        target: Destination,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let current = source.resolve(&self.instances);
        let Some(entry) = current.filter(|entry| quick::supported(entry)) else {
            self.show_operation_error(tr(cx, "home.quick-unavailable"));
            cx.notify();
            return;
        };
        if self.launch_block(entry, cx).is_some() {
            self.show_operation_error(tr(cx, "home.game-busy"));
            cx.notify();
            return;
        }
        if window.has_active_dialog(cx) {
            window.close_dialog(cx);
        }
        let directory = entry.location().directory().to_owned();
        self.launch_to(&directory, Some(target), window, cx);
    }
}
