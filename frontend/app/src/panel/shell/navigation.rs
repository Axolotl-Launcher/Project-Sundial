// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Keep the current destination mounted until the sidebar handoff completes.

use axlauncher_core::desktop::instance_model::InstanceId;
use axlauncher_ui::prelude::*;
use axlauncher_ui::{ActiveTheme, Context, Div, ElementId, Window, div, motion, v_flex};

use super::{PAGE_RADIUS, Page, RootView};
use crate::panel::instances::Workflow;
use axlauncher_ui::{
    AnyElement, AnyView, DismissEvent, Entity, EventEmitter, Focusable, IntoElement, Render,
    WindowExt,
};

#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub(super) enum SettingsSection {
    #[default]
    General,
    Runtime,
    Directories,
    Network,
}

#[derive(Default)]
pub(in crate::panel) struct Navigation {
    pub(super) manage_accounts: bool,
    pub(super) settings: SettingsSection,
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

impl RootView {
    pub(super) fn account_body(&self, window: &Window, cx: &Context<'_, Self>) -> AnyElement {
        use axlauncher_ui::{PageLayout, ScrollableElement};
        let manage = self.navigation.manage_accounts;
        let body = v_flex().w_full().flex_1().min_h_0();
        let panel = if manage {
            body.child(
                v_flex()
                    .id("manage-accounts")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scrollbar()
                    .child(PageLayout::new(window).body().child(self.accounts.clone())),
            )
        } else {
            body.child(self.accounts.read(cx).studio())
        };
        motion::slide_section(panel, "account-section", usize::from(manage)).into_any_element()
    }

    pub(super) fn account_section(
        &mut self,
        index: &usize,
        _: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.navigation.manage_accounts = *index == 1;
        self.update_studio_visibility(cx);
        cx.notify();
    }

    pub(super) fn update_studio_visibility(&self, cx: &mut Context<'_, Self>) {
        let visible = self.page == Page::Accounts && !self.navigation.manage_accounts;
        self.accounts
            .update(cx, |accounts, cx| accounts.show_studio(visible, cx));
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

    pub(super) fn selected_page(&self) -> Page {
        match self.navigation.pending.map_or(self.page, |(page, _)| page) {
            Page::InstanceContent(_) | Page::InstanceUpgrade(_) | Page::InstanceExport(_) => {
                Page::Instances
            }
            page => page,
        }
    }

    pub(in crate::panel) fn select_page(
        &mut self,
        page: Page,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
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

    pub(in crate::panel) fn navigate(
        &mut self,
        page: Page,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let slide = match (self.page, page) {
            (from, _) if from.is_workflow() => motion::PageSlide::Back,
            (_, to) if to.is_workflow() => motion::PageSlide::Forward,
            (Page::InstanceContent(_), Page::Instances) => motion::PageSlide::Back,
            (_, Page::InstanceContent(_)) | (Page::InstanceContent(_), Page::Discover) => {
                motion::PageSlide::Forward
            }
            _ => motion::PageSlide::Up,
        };
        // Discover callers bind a specific project or instance immediately after navigation.
        if !cx.reduce_motion()
            && (self.page.is_workflow()
                || page.is_workflow()
                || matches!(
                    (self.page, page),
                    (Page::Instances, Page::InstanceContent(_))
                        | (Page::InstanceContent(_), Page::Instances)
                ))
        {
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
        if page == Page::Instances && page_changed {
            self.reset_instance_browser();
            self.check_instance_directories(cx);
        }
        if page_changed && matches!(page, Page::Instances | Page::InstanceContent(_)) {
            self.load_pack_artwork(cx);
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
        if page_changed {
            self.navigation.entrance = slide;
        }
        let studio_changed = (self.page == Page::Accounts) != (page == Page::Accounts);
        self.page = page;
        if studio_changed {
            self.update_studio_visibility(cx);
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
            .when(exit.is_some(), |host| {
                host.child(div().absolute().inset_0().occlude())
            })
    }
}
