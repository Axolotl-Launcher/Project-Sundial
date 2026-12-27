// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! The panel owns navigation between the gallery and instance pages.
use super::{DataRoot, DesktopEvents, OpenInstance, Screenshots};
use crate::panel::RootView;
use axlauncher_ui::{AppContext, Context, Entity, Window};

impl RootView {
    pub(in crate::panel) fn new_screenshots(
        events: &DesktopEvents,
        paths: Option<&DataRoot>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Entity<Screenshots> {
        let gallery = cx.new(|cx| Screenshots::new(events.clone(), paths.cloned(), window, cx));
        cx.subscribe_in(&gallery, window, Self::open_screenshot_instance)
            .detach();
        gallery
    }

    pub(in crate::panel) fn set_screenshots_visible(
        &mut self,
        visible: bool,
        cx: &mut Context<'_, Self>,
    ) {
        if visible {
            self.check_instance_directories(cx);
            self.refresh_screenshots(cx);
        } else {
            self.screenshots.update(cx, |gallery, cx| gallery.close(cx));
        }
    }

    pub(in crate::panel) fn refresh_screenshots(&self, cx: &mut Context<'_, Self>) {
        let instances = self.instances.entries().cloned().collect();
        self.screenshots.update(cx, |gallery, cx| {
            gallery.open(instances, cx);
        });
    }

    fn open_screenshot_instance(
        &mut self,
        _: &Entity<Screenshots>,
        OpenInstance(path): &OpenInstance,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.open_tile(path, false, window, cx);
    }
}
