// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! The panel owns navigation and settings commits. The gallery emits user requests.
use super::{DataRoot, DesktopEvents, Request, Screenshots};
use crate::panel::RootView;
use axlauncher_core::desktop::settings::{ScreenshotGroupEdit as Edit, SettingsRequest};
use axlauncher_ui::{AppContext, Context, Entity, Window};

impl RootView {
    pub(in crate::panel) fn new_screenshots(
        events: &DesktopEvents,
        paths: Option<&DataRoot>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Entity<Screenshots> {
        let gallery = cx.new(|cx| Screenshots::new(events.clone(), paths.cloned(), window, cx));
        cx.subscribe_in(&gallery, window, Self::screenshot_request)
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
            self.screenshots.update(cx, |gallery, _| gallery.close());
        }
    }

    pub(in crate::panel) fn refresh_screenshots(&self, cx: &mut Context<'_, Self>) {
        let instances = self.instances.entries().cloned().collect();
        let writable = self.settings_client.is_some() && !self.settings_readonly();
        self.screenshots.update(cx, |gallery, cx| {
            gallery.open(instances, self.settings.clone(), writable, cx);
        });
    }

    fn screenshot_request(
        &mut self,
        _: &Entity<Screenshots>,
        request: &Request,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        match request {
            Request::OpenInstance(path) => self.open_tile(path, false, window, cx),
            Request::EditGroup(edit) => self.save_screenshot_group(edit, window, cx),
        }
    }

    fn save_screenshot_group(&self, edit: &Edit, window: &Window, cx: &mut Context<'_, Self>) {
        let Some(client) = self
            .settings_client
            .as_ref()
            .filter(|_| !self.settings_readonly())
        else {
            return;
        };
        let target = match edit {
            Edit::Create(name, _)
            | Edit::Add(name, _)
            | Edit::Remove(name, _)
            | Edit::Rename { to: name, .. } => Some(name.clone()),
            Edit::Delete(_) => None,
        };
        self.submit_settings(
            "screenshot-group",
            client.submit(SettingsRequest::ScreenshotGroup(edit.clone())),
            move |view, result, _, cx| {
                view.group_result(result, target, cx);
            },
            window,
            cx,
        );
    }

    fn group_result(
        &mut self,
        result: Result<(), axlauncher_core::desktop::settings::SettingsCommandError>,
        target: Option<String>,
        cx: &mut Context<'_, Self>,
    ) {
        if let Err(error) = result {
            self.show_operation_error(group_error(&error, cx));
            cx.notify();
            return;
        }
        self.screenshots.update(cx, |gallery, cx| {
            gallery.group_saved(self.settings.clone(), target, cx)
        });
    }
}

fn group_error(
    error: &axlauncher_core::desktop::settings::SettingsCommandError,
    cx: &axlauncher_ui::App,
) -> String {
    if error.is_screenshot_group_conflict() {
        crate::i18n::tr(cx, "screenshots.group-conflict").to_owned()
    } else {
        error.to_string()
    }
}
