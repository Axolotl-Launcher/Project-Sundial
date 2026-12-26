// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Keep the current destination mounted until the sidebar handoff completes.

use axlauncher_core::desktop::instance_model::InstanceId;
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, Context, Div, ElementId, PAGE_RADIUS, Window, div, motion, v_flex,
};

use super::{CreationOrigin, Page, RootView};
use crate::panel::instances::Workflow;
use axlauncher_ui::{
    AnyElement, AnyView, DismissEvent, Entity, EventEmitter, Focusable, IntoElement, Render,
    WindowExt,
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum SettingsSection {
    General,
    Directories,
    Connections,
    Runtime,
    Network,
}

pub(super) const GROUPS: [(&str, &[SettingsSection]); 2] = {
    use SettingsSection::{Connections, Directories, General, Network, Runtime};
    [
        ("settings.launcher", &[General, Directories, Connections]),
        ("settings.game", &[Runtime, Network]),
    ]
};

pub(super) struct SettingsNavigation {
    pub(super) current: SettingsSection,
    pub(super) os_version: Option<String>,
    pub(super) collapsed: [bool; GROUPS.len()],
}

impl Default for SettingsNavigation {
    fn default() -> Self {
        Self {
            current: SettingsSection::General,
            os_version: axlauncher_core::desktop::settings::SettingsClient::os_version(),
            collapsed: [false; GROUPS.len()],
        }
    }
}

#[derive(Default)]
pub(in crate::panel) struct Navigation {
    pub(super) settings: SettingsNavigation,
    workflow: Option<MountedWorkflow>,
    pending: Option<(Page, motion::PageSlide)>,
    entrance: motion::PageSlide,
}

struct MountedWorkflow {
    parent: Page,
    body: AnyView,
    focus: axlauncher_ui::FocusHandle,
}

impl Navigation {
    pub(super) fn workflow_parent(&self) -> Option<Page> {
        self.workflow.as_ref().map(|workflow| workflow.parent)
    }

    pub(super) fn workflow_body(&self) -> AnyElement {
        self.workflow
            .as_ref()
            .map(|workflow| workflow.body.clone().into_any_element())
            .unwrap_or_else(|| div().into_any_element())
    }
}

impl Page {
    fn is_workflow(self) -> bool {
        matches!(self, Self::InstanceUpgrade(_) | Self::InstanceExport(_))
    }
}

impl EventEmitter<Page> for RootView {}

impl RootView {
    pub(in crate::panel) fn bind_back_shortcut(window: &Window, cx: &mut Context<'_, Self>) {
        let owner = window.window_handle();
        cx.observe_keystrokes(move |view, event, window, cx| {
            let key = &event.keystroke;
            let active = window.window_handle() == owner;
            let alt = key.modifiers == axlauncher_ui::Modifiers::alt();
            let editing = event
                .context_stack
                .iter()
                .any(|context| context.contains("Input"));
            let available = active && alt && !editing && event.action.is_none();
            match key.key.as_str() {
                "left" if available => view.go_back(window, cx),
                _ => (),
            }
        })
        .detach();
    }

    pub(in crate::panel) fn enter_workflow(
        &mut self,
        workflow: Workflow,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        window.close_dialog(cx);
        match workflow {
            Workflow::Upgrade(id, editor) => {
                self.mount_workflow(Page::InstanceUpgrade(id), editor, window, cx)
            }
            Workflow::Export(id, editor) => {
                self.mount_workflow(Page::InstanceExport(id), editor, window, cx)
            }
        }
    }

    fn mount_workflow<T: Render + Focusable + EventEmitter<DismissEvent> + 'static>(
        &mut self,
        page: Page,
        editor: Entity<T>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        cx.subscribe_in(&editor, window, |view, _, _: &DismissEvent, window, cx| {
            view.leave_workflow(window, cx)
        })
        .detach();
        self.navigation.workflow = Some(MountedWorkflow {
            parent: self.page,
            focus: editor.read(cx).focus_handle(cx),
            body: editor.into(),
        });
        self.navigate(page, window, cx);
    }

    pub(super) fn leave_workflow(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let Some(workflow) = &self.navigation.workflow else {
            return;
        };
        let parent = match workflow.parent {
            Page::InstanceContent(id) if self.content_instance_entry(id).is_some() => {
                workflow.parent
            }
            _ => Page::Instances,
        };
        self.navigate(parent, window, cx);
    }

    fn sync_workflow(&mut self, page: Page, window: &mut Window, cx: &mut Context<'_, Self>) {
        if !page.is_workflow() {
            self.navigation.workflow = None;
            return;
        }
        if let Some(workflow) = &self.navigation.workflow {
            workflow.focus.focus(window, cx);
        }
    }

    pub(in crate::panel) fn show_new_instance(
        &mut self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let origin = if self.page == Page::Home {
            CreationOrigin::Home
        } else {
            CreationOrigin::Library
        };
        self.navigate(Page::NewInstance(origin), window, cx);
    }

    pub(super) fn selected_page(&self) -> Page {
        match self.navigation.pending.map_or(self.page, |(page, _)| page) {
            Page::Article => Page::Home,
            Page::NewInstance(_) => Page::Instances,
            Page::InstanceContent(_) | Page::InstanceUpgrade(_) | Page::InstanceExport(_) => {
                Page::Instances
            }
            page => page,
        }
    }

    pub(super) fn open_article(
        &mut self,
        url: &str,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if self.page == Page::Home
            && self.navigation.pending.is_none()
            && self.prepare_article(url, cx)
        {
            self.navigate(Page::Article, window, cx);
        }
    }

    pub(in crate::panel) fn select_page(
        &mut self,
        page: Page,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if self.page == Page::Article && page == Page::Home {
            return self.navigate(page, window, cx);
        }
        if self.page == page || cx.reduce_motion() {
            self.activate_page(page, motion::PageSlide::Still, window, cx);
            return;
        }
        // Another click during the fade only replaces the destination.
        self.navigation.pending = Some((page, motion::PageSlide::Up));
        cx.notify();
    }

    fn finish_page_exit(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if let Some((page, slide)) = self.navigation.pending.take() {
            self.activate_page(page, slide, window, cx);
        }
    }

    pub(super) fn go_back(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if self.navigation.pending.is_some() || window.has_active_dialog(cx) {
            return;
        }
        match self.page {
            Page::Article => self.navigate(Page::Home, window, cx),
            Page::NewInstance(origin) => self.navigate(origin.page(), window, cx),
            Page::InstanceContent(_) => self.navigate(Page::Instances, window, cx),
            Page::InstanceUpgrade(_) | Page::InstanceExport(_) => self.leave_workflow(window, cx),
            Page::Lab if self.lab.read(cx).tool_title(cx).is_some() => {
                self.lab.update(cx, axlauncher_lab::LabHome::back);
            }
            Page::Discover => self
                .discover
                .update(cx, |view, cx| view.back_from_project(window, cx)),
            _ => return,
        }
        cx.stop_propagation();
    }

    pub(in crate::panel) fn return_to_instance_content(
        &mut self,
        id: InstanceId,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if self.page != Page::Discover || self.navigation.pending.is_some() {
            return;
        }
        let destination = match self.content_instance_entry(id) {
            Some(_) => Page::InstanceContent(id),
            None => Page::Instances,
        };
        // Discover has already played the detail page's exit.
        self.activate_page(destination, motion::PageSlide::Back, window, cx);
    }

    pub(in crate::panel) fn leave_deleted_instance(
        &mut self,
        id: InstanceId,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if self.page == Page::InstanceContent(id) && self.navigation.pending.is_none() {
            self.activate_page(Page::Instances, motion::PageSlide::Back, window, cx);
        }
    }

    pub(in crate::panel) fn navigate(
        &mut self,
        page: Page,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        use motion::PageSlide::{Back, Forward, Up};
        let (slide, wait_for_exit) = match (self.page, page) {
            (Page::NewInstance(_), _) => (Back, true),
            (_, Page::NewInstance(_)) => (Forward, true),
            (from, _) if from.is_workflow() => (Back, true),
            (_, to) if to.is_workflow() => (Forward, true),
            (Page::Article, Page::Home) | (Page::InstanceContent(_), Page::Instances) => {
                (Back, true)
            }
            (Page::Home, Page::Article) | (Page::Instances, Page::InstanceContent(_)) => {
                (Forward, true)
            }
            // Discover callers bind a specific project or instance immediately after navigation.
            (_, Page::InstanceContent(_)) | (Page::InstanceContent(_), Page::Discover) => {
                (Forward, false)
            }
            _ => (Up, false),
        };
        if wait_for_exit && !cx.reduce_motion() {
            self.navigation.pending = Some((page, slide));
            cx.notify();
            return;
        }
        self.activate_page(page, slide, window, cx);
    }

    fn activate_page(
        &mut self,
        page: Page,
        slide: motion::PageSlide,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.navigation.pending = None;
        let page_changed = self.page != page;
        let returning_to_feed = self.page == Page::Article && page == Page::Home;
        if self.home_page_is_open() && page != Page::Article {
            self.close_article();
        }
        if (self.page == Page::Screenshots) != (page == Page::Screenshots) {
            self.set_screenshots_visible(page == Page::Screenshots, cx);
        }
        if page_changed {
            self.accounts.update(cx, |panel, cx| panel.dismiss_menu(cx));
        }
        if page == Page::Instances && page_changed {
            self.reset_instance_browser();
            self.check_instance_directories(cx);
        }
        if page_changed && matches!(page, Page::Instances | Page::InstanceContent(_)) {
            self.load_instance_artwork(cx);
        }
        if (self.page == Page::Downloads) != (page == Page::Downloads) {
            self.downloads
                .update(cx, |view, cx| view.set_visible(page == Page::Downloads, cx));
        }
        if page_changed && page == Page::Lab {
            self.lab
                .update(cx, |lab, cx| lab.open(self.paths.clone(), cx));
        } else if page_changed && self.page == Page::Lab {
            self.lab.update(cx, |lab, cx| lab.close(cx));
        }
        let content_was_open = self.content_surface_is_open();
        let discover_changed =
            page_changed && (self.page == Page::Discover || page == Page::Discover);
        let studio_changed = (self.page == Page::Accounts) != (page == Page::Accounts);
        self.page = page;
        if page_changed {
            self.navigation.entrance = slide;
            cx.emit(page);
        }
        if page_changed && page == Page::Home && !returning_to_feed {
            self.home.reset_scroll();
            self.refresh_home(true, cx);
        }
        if studio_changed {
            self.accounts
                .update(cx, |view, cx| view.show_studio(page == Page::Accounts, cx));
        }
        self.sync_workflow(page, window, cx);
        if discover_changed && page == Page::Discover {
            self.discover.update(cx, |view, cx| view.browse(window, cx));
        } else if discover_changed {
            self.discover.update(cx, |view, cx| view.leave_discover(cx));
        }
        match (self.content_surface_is_open(), page_changed) {
            (true, true) => self.open_content_index(window, cx),
            (true, false) => self.sync_content_index(window, cx),
            (false, _) if content_was_open => self.close_content_index(cx),
            _ => (),
        }
        cx.notify();
    }

    pub(super) fn render_page(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> Div {
        let key = match self.page {
            Page::InstanceExport(id) => ElementId::from(format!("export-page-{id:?}")),
            Page::InstanceUpgrade(id) => ElementId::from(format!("upgrade-page-{id:?}")),
            Page::InstanceContent(id) => ElementId::from(format!("instance-content-{id:?}")),
            page => ElementId::from((ElementId::from("page-content"), page.navigation_id())),
        };
        let exit = self.navigation.pending.map(|(_, slide)| slide);
        let content = self.render_page_content(window, cx);
        let page = self
            .navigation
            .entrance
            .enter(content, key.clone(), window, cx);
        let (page, finished) =
            motion::exit_page(div().size_full().child(page), key, exit, window, cx);
        if finished {
            cx.defer_in(window, Self::finish_page_exit);
        }
        v_flex()
            .relative()
            .h_full()
            .flex_1()
            .min_w_0()
            .bg(cx.theme().background)
            .rounded_tl(PAGE_RADIUS)
            .overflow_hidden()
            .child(page)
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .rounded_tl(PAGE_RADIUS)
                    .border_t_1()
                    .border_l_1()
                    .border_color(cx.theme().sidebar_border),
            )
            .when(exit.is_some(), |host| {
                host.child(div().absolute().inset_0().occlude())
            })
    }
}
