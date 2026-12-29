// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::{Page, RootView};
use crate::i18n::tr;
use axlauncher_core::desktop::instance_model::InstanceId;
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    Button, Context, DesignIcon, TitleNavigation, breadcrumb, breadcrumb_item, px,
    square_icon_button,
};

impl RootView {
    pub(in crate::panel) fn open_from_instance(
        &mut self,
        page: Page,
        window: &mut axlauncher_ui::Window,
        cx: &mut Context<'_, Self>,
    ) {
        let Some(origin) = self.content_instance() else {
            return self.select_page(page, window, cx);
        };
        self.navigate(page, window, cx);
        self.navigation.instance_origin = Some(origin);
    }

    pub(in crate::panel) fn refresh_trail(&self, page: Page, cx: &mut Context<'_, Self>) {
        if self.page == page {
            cx.notify();
        }
    }

    pub(super) fn page_trail(&self, top: bool, cx: &Context<'_, Self>) -> Option<TitleNavigation> {
        let detail = self.origin_trail(cx).or_else(|| self.detail_trail(cx));
        if top && detail.is_none() {
            return None;
        }
        let back = detail.as_ref().map(|_| {
            square_icon_button(
                "navigate-back",
                DesignIcon::ArrowLeft,
                tr(cx, "navigation.back"),
                false,
                cx,
            )
            .debug_selector(|| "navigate-back".into())
            .on_click(cx.listener(|view, _, window, cx| view.go_back(window, cx)))
        });
        let items = detail.unwrap_or_else(|| {
            vec![
                breadcrumb_item("current-page", self.page.label(cx), true, cx)
                    .debug_selector(|| "current-page".into())
                    .icon(self.page.icon())
                    .hover_tooltip(false),
            ]
        });
        let trail = if top {
            // The current page identifies itself. Keep the nearest actionable parent.
            let parent = items
                .into_iter()
                .rev()
                .nth(1)
                .map(|item| item.flex_shrink_1());
            breadcrumb(parent, cx)
        } else {
            breadcrumb(items, cx)
        }
        .debug_selector(|| "page-breadcrumbs".into());
        Some(TitleNavigation { back, trail })
    }

    fn origin_trail(&self, cx: &Context<'_, Self>) -> Option<Vec<Button>> {
        let id = self.trail_origin(cx)?;
        let title = match self.page {
            Page::Lab => self.lab.read(cx).tool_title(cx)?,
            _ => self.page.label(cx),
        };
        Some(vec![
            Self::library_link(cx),
            self.catalog_parent(Some(id), cx)
                .debug_selector(|| "instance-origin".into()),
            breadcrumb_item("current-destination", title, true, cx),
        ])
    }

    fn detail_trail(&self, cx: &Context<'_, Self>) -> Option<Vec<Button>> {
        let mut items = Vec::new();
        match self.page {
            Page::Article => {
                let title = self.article_title(cx)?.to_owned();
                let back = breadcrumb_item("news-back", tr(cx, "news.title"), false, cx)
                    .icon(self.page.icon())
                    .flex_shrink_0()
                    .on_click(cx.listener(|view, _, window, cx| view.go_back(window, cx)));
                items.push(back);
                items.push(breadcrumb_item("current-article", title, true, cx));
            }
            Page::NewInstance(origin) => return Some(self.creation_trail(origin.into(), cx)),
            Page::InstanceContent(id) => {
                items.push(Self::library_link(cx));
                items.push(breadcrumb_item(
                    "current-instance",
                    self.instance_label(id, cx),
                    true,
                    cx,
                ));
            }
            Page::InstanceUpgrade(id) | Page::InstanceExport(id) => {
                items.push(Self::library_link(cx));
                let entry =
                    breadcrumb_item("workflow-back", self.instance_label(id, cx), false, cx)
                        .debug_selector(|| "workflow-back".into())
                        .min_w(px(48.))
                        .on_click(cx.listener(move |v, _, w, cx| v.workflow_instance(id, w, cx)));
                items.push(entry);
                items.push(breadcrumb_item(
                    "current-operation",
                    self.page.label(cx),
                    true,
                    cx,
                ));
            }
            Page::Lab => {
                let title = self.lab.read(cx).tool_title(cx)?;
                let parent = breadcrumb_item("lab-back-to-tools", self.page.label(cx), false, cx)
                    .icon(self.page.icon())
                    .accessibility_label(tr(cx, "lab.back"))
                    .flex_shrink_0()
                    .on_click(cx.listener(|view, _, window, cx| view.go_back(window, cx)));
                items.push(parent);
                items.push(breadcrumb_item("current-tool", title, true, cx));
            }
            Page::Discover => {
                let (instance, title) = self.discover.read(cx).project_trail(cx)?;
                items.extend(instance.map(|_| Self::library_link(cx)));
                items.push(self.catalog_parent(instance, cx));
                items.push(breadcrumb_item("current-project", title, true, cx));
            }
            _ => return None,
        }
        Some(items)
    }

    fn creation_trail(&self, parent: Page, cx: &Context<'_, Self>) -> Vec<Button> {
        let back = breadcrumb_item("creation-back", parent.label(cx), false, cx)
            .icon(parent.icon())
            .on_click(cx.listener(|view, _, window, cx| view.go_back(window, cx)));
        vec![
            back,
            breadcrumb_item("current-page", self.page.label(cx), true, cx),
        ]
    }

    fn instance_label(&self, id: InstanceId, cx: &Context<'_, Self>) -> String {
        self.content_instance_entry(id).map_or_else(
            || tr(cx, "navigation.instance-content").to_owned(),
            |entry| entry.name().to_owned(),
        )
    }

    fn library_link(cx: &Context<'_, Self>) -> Button {
        breadcrumb_item(
            "instance-content-back",
            tr(cx, "navigation.instances"),
            false,
            cx,
        )
        .debug_selector(|| "instance-content-back".into())
        .accessibility_label(tr(cx, "instances.content-back"))
        .icon(DesignIcon::LibraryBig)
        .flex_shrink_0()
        .on_click(cx.listener(|view, _, window, cx| view.navigate(Page::Instances, window, cx)))
    }

    fn workflow_instance(
        &mut self,
        id: InstanceId,
        window: &mut axlauncher_ui::Window,
        cx: &mut Context<'_, Self>,
    ) {
        if self.navigation.workflow_parent() == Some(Page::Instances)
            && self.content_instance_entry(id).is_some()
        {
            self.navigate(Page::InstanceContent(id), window, cx);
            return;
        }
        self.leave_workflow(window, cx);
    }

    fn catalog_parent(&self, instance: Option<InstanceId>, cx: &Context<'_, Self>) -> Button {
        let (label, back) = match instance {
            Some(id) => (
                self.instance_label(id, cx),
                "discover.back-to-instance-content",
            ),
            None => (
                tr(cx, "navigation.discover").to_owned(),
                "discover.back-to-results",
            ),
        };
        breadcrumb_item("discover-back-to-results", label, false, cx)
            .accessibility_label(tr(cx, back))
            .when(instance.is_none(), |b| {
                b.icon(DesignIcon::Compass).flex_shrink_0()
            })
            .on_click(cx.listener(|view, _, window, cx| view.go_back(window, cx)))
    }
}

#[cfg(all(test, debug_assertions))]
#[path = "../../../../../tests/frontend/app/src/panel/shell/breadcrumbs.rs"]
mod tests;
