// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_core::desktop::{
    content::ContentClient, events::DesktopEvents, instance_model::Instance,
};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    AnyElement, Context, Div, Entity, IntoElement, Label, Window, div, px, v_flex,
};

use crate::{discover::InstanceSearch, i18n::tr};

use super::super::instances::{BrowseContent, ContentIndexDebug};
use super::{Page, RootView};

#[path = "instance_content/pack.rs"]
mod pack;

impl RootView {
    fn open_content_project(
        &mut self,
        _: &Entity<ContentIndexDebug>,
        project: &super::super::instances::OpenContentProject,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let Some((provider, key)) = super::super::instances::discover_project(&project.0) else {
            return;
        };
        let instance = self.content_instance();
        self.discover.update(cx, |discover, cx| {
            discover.open_project(provider, key, instance, window, cx)
        });
        self.navigate(Page::Discover, window, cx);
    }

    pub(in crate::panel) fn new_content_index(
        events: DesktopEvents,
        client: ContentClient,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Entity<ContentIndexDebug> {
        let panel = cx.new(|cx| ContentIndexDebug::new(events, client, window, cx));
        cx.subscribe_in(&panel, window, Self::open_content_project)
            .detach();
        cx.subscribe_in(&panel, window, Self::browse_instance_content)
            .detach();
        cx.subscribe(
            &panel,
            |view, _, feedback: &super::super::instances::ContentFeedback, cx| {
                view.show_operation_success(feedback.0.clone());
                cx.notify();
            },
        )
        .detach();
        panel
    }

    pub(super) fn render_instance_content(
        &self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let instance = self
            .content_instance()
            .and_then(|id| self.content_instance_entry(id));
        let Some(instance) = instance else {
            return v_flex()
                .size_full()
                .child(
                    div()
                        .px_6()
                        .py_4()
                        .child(Label::new(tr(cx, "content-index.no-instance"))),
                )
                .into_any_element();
        };
        let compact = window.viewport_size().width < px(920.);
        let header = self.render_detail_header(instance, compact, window, cx);
        let body = self.instance_section(instance, cx);
        v_flex()
            .size_full()
            .child(header)
            .child(body)
            .into_any_element()
    }

    fn render_detail_header(
        &self,
        entry: &Instance,
        compact: bool,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Div {
        let hero = self.instance_banner(entry, compact, self.pack_actions(entry, cx), window, cx);
        v_flex()
            .debug_selector(|| "instance-detail-header".into())
            .flex_shrink_0()
            .px(if compact { px(16.) } else { px(28.) })
            .py_2()
            .gap_2()
            .child(hero)
            .children(self.pack_update_strip(entry, cx))
            .child(self.detail_sections(entry, compact, cx))
    }

    pub(in crate::panel) fn browse_instance_content(
        &mut self,
        _: &Entity<ContentIndexDebug>,
        request: &BrowseContent,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let Some(entry) = self
            .content_instance()
            .and_then(|id| self.content_instance_entry(id))
        else {
            return;
        };
        if matches!(request, BrowseContent::Schematics) {
            use axlauncher_core::desktop::instance_queries::{FolderLocation, InstanceFolder};
            let location = FolderLocation::new(entry, InstanceFolder::Schematics);
            self.select_section(Some(location), window, cx);
            return;
        }
        let (Some(instance), Some(paths)) = (entry.content_instance(), self.paths.clone()) else {
            return;
        };
        let source = InstanceSearch::new(
            instance,
            entry.name().to_owned(),
            self.content_client.bind(paths),
        );
        let Some(source) = source else {
            return;
        };
        self.open_from_instance(Page::Discover, window, cx);
        self.discover
            .update(cx, |view, cx| view.open_instance(source, window, cx));
    }
}
