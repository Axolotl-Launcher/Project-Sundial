// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Page-level navigation follows the origin of the open view.
use super::{Page, RootView};
use crate::i18n::tr;
use axlauncher_core::desktop::instance_model::InstanceId;
use axlauncher_ui::prelude::*;
use axlauncher_ui::{Button, Context, DesignIcon, Div, breadcrumb, breadcrumb_item, px};

impl RootView {
    pub(in crate::panel) fn refresh_trail(&self, page: Page, cx: &mut Context<'_, Self>) {
        if self.page == page {
            cx.notify();
        }
    }

    pub(super) fn page_trail(&self, cx: &Context<'_, Self>) -> Div {
        let items = self.detail_trail(cx).unwrap_or_else(|| {
            vec![
                breadcrumb_item("current-page", self.page.label(cx), true, cx)
                    .debug_selector(|| "current-page".into())
                    .icon(self.page.icon())
                    .hover_tooltip(false),
            ]
        });
        breadcrumb(items, cx).debug_selector(|| "page-breadcrumbs".into())
    }

    fn detail_trail(&self, cx: &Context<'_, Self>) -> Option<Vec<Button>> {
        let mut items = Vec::new();
        match self.page {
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
                let lab = self.lab.clone();
                let parent = breadcrumb_item("lab-back-to-tools", self.page.label(cx), false, cx)
                    .icon(self.page.icon())
                    .accessibility_label(tr(cx, "lab.back"))
                    .flex_shrink_0()
                    .on_click(move |_, _, cx| lab.update(cx, axlauncher_lab::LabHome::back));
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
        let discover = self.discover.clone();
        breadcrumb_item("discover-back-to-results", label, false, cx)
            .accessibility_label(tr(cx, back))
            .when(instance.is_none(), |b| {
                b.icon(DesignIcon::Compass).flex_shrink_0()
            })
            .on_click(move |_, window, cx| {
                discover.update(cx, |view, cx| view.back_from_project(window, cx))
            })
    }
}

#[cfg(all(test, debug_assertions))]
#[path = "../../../../../tests/frontend/app/src/panel/shell/breadcrumbs.rs"]
mod tests;
