// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Shared sections in project previews and full pages.

use crate::i18n::tr;
use axlauncher_content_render::ContentImages;
use axlauncher_core::desktop::{
    DesktopRuntime,
    content_catalog::{ProjectDetails, ProjectKind, Provider, VersionSummary},
};
use axlauncher_ui::{
    ActiveTheme, AnyElement, App, AppContext, Context, Div, Entity, IntoElement, Task, Window, div,
    drawer_section, h_flex, prelude::*, px, skeleton_block, skeleton_group, skeleton_line, v_flex,
};
use std::rc::Rc;

/// Delay before loading project details in the sidebar.
const PROJECT_LOAD_DELAY: std::time::Duration = std::time::Duration::from_millis(200);

mod dependencies;
mod packs;
mod safety;
pub(super) use safety::Safety;

fn related_placeholder(
    id: &'static str,
    rows: usize,
    badges: bool,
    cx: &App,
) -> impl IntoElement + use<> {
    let widths = [0.76, 0.56, 0.68, 0.84];
    let items = widths
        .into_iter()
        .take(rows)
        .enumerate()
        .map(|(slot, width)| {
            h_flex()
                .id(("related-placeholder", slot))
                .h_7()
                .gap_2()
                .px_1()
                .child(skeleton_block(cx).size_5().flex_none())
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(skeleton_line("name", width, cx)),
                )
                .when(badges, |row| {
                    row.child(
                        div()
                            .id("badge")
                            .w(px(56.))
                            .child(skeleton_block(cx).h_4().rounded_full()),
                    )
                })
        });
    skeleton_group(id, tr(cx, "discover.related.loading"))
        .w_full()
        .gap_1()
        .children(items)
}

pub(super) fn section(title: &'static str, cx: &App) -> Div {
    section_surface(cx).child(drawer_section(tr(cx, title), None, cx))
}

pub(super) fn section_surface(cx: &App) -> Div {
    v_flex()
        .w_full()
        .min_w_0()
        .gap_3()
        .p_4()
        .rounded_xl()
        .bg(cx.theme().group_box)
        .border_1()
        .border_color(cx.theme().border)
        .text_sm()
        .text_color(cx.theme().foreground)
}

pub(super) type Open = Rc<dyn Fn(Provider, String, &mut Window, &mut App)>;

#[derive(Clone)]
struct Browse {
    provider: Provider,
    images: ContentImages,
    runtime: DesktopRuntime,
    open: Open,
}

pub(super) struct Related {
    pub(super) dependencies: Option<Entity<dependencies::Dependencies>>,
    pub(super) packs: Option<Entity<packs::Packs>>,
}

impl Related {
    pub(super) fn include_page(&self, project: &str, page: &[VersionSummary], cx: &mut App) {
        if let Some(list) = &self.dependencies {
            list.update(cx, |list, cx| list.include_page(project, page, cx));
        }
    }

    pub(super) fn load(
        details: &ProjectDetails,
        runtime: DesktopRuntime,
        images: ContentImages,
        open: Open,
        cx: &mut App,
    ) -> Self {
        let project = &details.project;
        let provider = project.source;
        let browse = Browse {
            provider,
            runtime,
            images,
            open,
        };
        let dependencies = (provider != Provider::BbsMc)
            .then(|| cx.new(|cx| dependencies::Dependencies::new(details, browse.clone(), cx)));
        let packs = (provider == Provider::Modrinth
            && !project.kinds.contains(&ProjectKind::Modpack))
        .then(|| cx.new(|cx| packs::Packs::new(project.id.clone(), browse, cx)));
        Self {
            dependencies,
            packs,
        }
    }
}

impl Browse {
    fn row(
        &self,
        id: Option<&str>,
        name: &str,
        icon: Option<&str>,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let art = super::project_icon::icon_image(icon, &self.images, window, cx);
        let row = h_flex()
            .w_full()
            .min_w_0()
            .gap_2()
            .flex_1()
            .py_1()
            .px_1()
            .rounded_md()
            .child(
                div()
                    .size_5()
                    .flex_shrink_0()
                    .rounded_md()
                    .overflow_hidden()
                    .child(art),
            )
            .child(div().flex_1().min_w_0().truncate().child(name.to_owned()));
        let Some(id) = id else {
            return row.into_any_element();
        };
        let open = self.open.clone();
        let source = self.provider;
        let id = id.to_owned();
        let selector = id.clone();
        row.id("open-project")
            .debug_selector(move || format!("related:{selector}"))
            .cursor_pointer()
            .hover(|style| style.bg(cx.theme().secondary_hover))
            .on_click(move |_, window, cx| {
                cx.stop_propagation();
                open(source, id.clone(), window, cx);
            })
            .into_any_element()
    }
}

fn request<V: 'static, T: Send + 'static>(
    cx: &mut Context<'_, V>,
    load: impl FnOnce() -> T + Send + 'static,
    receive: impl FnOnce(&mut V, T) + 'static,
) -> Task<()> {
    cx.spawn(async move |view, cx| {
        // Skip projects the user passes over while moving through search results.
        cx.background_executor().timer(PROJECT_LOAD_DELAY).await;
        let result = cx.background_spawn(async move { load() }).await;
        if view
            .update(cx, |view, cx| {
                receive(view, result);
                cx.notify();
            })
            .is_err()
        {
            tracing::debug!("Project sidebar closed during lookup");
        }
    })
}

fn hint(key: &'static str, cx: &App) -> Div {
    div()
        .text_xs()
        .whitespace_normal()
        .text_color(cx.theme().muted_foreground)
        .child(tr(cx, key))
}
