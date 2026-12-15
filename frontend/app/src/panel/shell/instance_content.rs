// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! The content page of one instance: its detail header, then the content tools
//! and list, with a route into Discover bound to the instance.

use axlauncher_core::desktop::{
    content::ContentClient, events::DesktopEvents, instance_model::Instance,
};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, AnyElement, Button, Context, DesignIcon, Div, Entity, FontWeight, Icon,
    IntoElement, Label, ScrollableElement, Window, div, h_flex,
    library::{Tone, button},
    px, v_flex,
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
                .child(div().p_4().child(self.back_button(cx)))
                .child(
                    div()
                        .px_6()
                        .py_4()
                        .child(Label::new(tr(cx, "content-index.no-instance"))),
                )
                .into_any_element();
        };
        let compact = window.viewport_size().width < px(920.);
        let tools = self.instance_tools(instance, cx);
        let header = self.render_detail_header(instance, compact, window, cx);
        let body = match tools {
            Some(tools) => v_flex()
                .id("instance-settings")
                .flex_1()
                .min_h_0()
                .px_6()
                .pb_4()
                .overflow_y_scrollbar()
                .children(pack::pack_meta(instance, cx))
                .child(tools)
                .into_any_element(),
            None => self.content_index.clone().into_any_element(),
        };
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
        let breadcrumb = self.breadcrumb(entry.name().to_owned(), cx);
        let hero = self.instance_banner(entry, compact, self.pack_actions(entry, cx), window, cx);
        v_flex()
            .debug_selector(|| "instance-detail-header".into())
            .flex_shrink_0()
            .px(if compact { px(16.) } else { px(28.) })
            .py_2()
            .gap_2()
            .child(breadcrumb)
            .child(hero)
            .children(self.pack_update_strip(entry, cx))
            .child(self.detail_sections(entry, compact, cx))
    }

    fn breadcrumb(&self, name: String, cx: &Context<'_, Self>) -> Div {
        h_flex()
            .gap_2()
            .min_w_0()
            .child(self.back_button(cx))
            .child(
                Icon::new(DesignIcon::ChevronRight)
                    .size(px(14.))
                    .text_color(cx.theme().muted_foreground),
            )
            .child(
                div()
                    .truncate()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(name),
            )
    }

    fn back_button(&self, cx: &Context<'_, Self>) -> Button {
        button("instance-content-back", Tone::Plain, cx)
            .icon(DesignIcon::ChevronLeft)
            .label(tr(cx, "navigation.instances"))
            .accessibility_label(tr(cx, "instances.content-back"))
            .px_0()
            .on_click(cx.listener(|view, _, window, cx| {
                view.close_instance_tools(cx);
                view.navigate(Page::Instances, window, cx)
            }))
    }

    /// Opens Discover bound to the page's instance when the content tools ask for it.
    pub(in crate::panel) fn browse_instance_content(
        &mut self,
        _: &Entity<ContentIndexDebug>,
        _: &BrowseContent,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let Some(entry) = self
            .content_instance()
            .and_then(|id| self.content_instance_entry(id))
        else {
            return;
        };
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
        self.navigate(Page::Discover, window, cx);
        self.discover
            .update(cx, |view, cx| view.open_instance(source, window, cx));
    }
}
