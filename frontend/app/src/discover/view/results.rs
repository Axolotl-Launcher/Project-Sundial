// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Search rows and the actions shared with result cards.

use std::rc::Rc;

use axlauncher_content_render::ContentImages;
use axlauncher_core::desktop::content_catalog::{ProjectKind, ProjectSummary, Provider};
use axlauncher_ui::kit::component::menu::{ContextMenuExt, PopupMenuItem};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    AnyElement, App, AppContext, ClickEvent, Context, DesignIcon, Disableable, Div, ElementId,
    Icon, IconName, IntoElement, ListRowKind, MouseButton, Pixels, Stateful, TagKind, Window,
    card_action, card_action_shape, card_stat, card_status, card_summary, div, h_flex, img,
    installed_content_button, list_primary, list_row, list_title, px, relative, result_icon, tag,
    v_flex,
};
#[path = "results/links.rs"]
mod links;

use super::super::instance::InstanceAction;
use super::super::preview::PreviewOrigin;
use super::super::{
    Discover, DiscoverEvent,
    project_labels::{category_labels, primary_name, result_stats},
    provider_label,
};
use crate::i18n::tr;
use crate::modpacks::catalog_versions::{CatalogProject, CatalogVersions};

const LIST_RADIUS: Pixels = px(14.);
const STATS_WIDTH: Pixels = px(284.);
const STATS_MIN_WIDTH: Pixels = px(200.);
const CATEGORY_WIDTH: Pixels = px(140.);
const ROW_ACTION_WIDTH: Pixels = px(96.);

/// How a result is drawn, which decides the action's emphasis.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Surface {
    Row,
    Card,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ResultCommand {
    Pack { enabled: bool },
    Instance(InstanceAction),
    Download,
}

impl ResultCommand {
    fn appearance(self, cx: &App) -> (&'static str, Icon, bool) {
        let download = || Icon::new(DesignIcon::Download);
        let check = || Icon::new(IconName::Check);
        let retry = || Icon::new(IconName::Redo);
        let (key, icon, enabled) = match self {
            Self::Instance(InstanceAction::Checking) => {
                ("content-cart.checking-installed", download(), false)
            }
            Self::Instance(InstanceAction::Installed) => ("content-cart.installed", check(), false),
            Self::Instance(InstanceAction::Retry) => {
                ("content-cart.retry-installed", retry(), true)
            }
            Self::Instance(InstanceAction::Available { selected: true }) => {
                ("discover.unpick", check(), true)
            }
            Self::Instance(InstanceAction::Available { selected: false }) => {
                ("content-cart.install", download(), true)
            }
            Self::Pack { enabled } => ("content-cart.install", download(), enabled),
            Self::Download => ("discover.download", download(), true),
        };
        (tr(cx, key), icon, enabled)
    }
}

impl Discover {
    pub(super) fn render_list(
        &self,
        projects: &[ProjectSummary],
        images: &ContentImages,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let rows: Vec<_> = projects
            .iter()
            .enumerate()
            .map(|(index, project)| self.render_row(index, project, images, window, cx))
            .collect();
        list_surface(rows, cx)
    }

    fn render_row(
        &self,
        index: usize,
        project: &ProjectSummary,
        images: &ContentImages,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let kind = ListRowKind::Resource;
        let name = primary_name(project, cx).to_owned();
        let action = self.instance_action(project);
        let status = self.result_status(project, action, cx);
        let icon = project
            .icon_url
            .as_deref()
            .and_then(|url| images.load(url, window, cx));
        let compact = self.presentation.compact();
        let size = if compact { px(42.) } else { px(50.) };
        let art = result_icon(&name, icon.map(img), size, px(15.), cx);
        let title = h_flex()
            .min_w_0()
            .gap_2()
            .child(list_title(kind, name, false, cx))
            .children(
                status
                    .filter(|_| action != Some(InstanceAction::Installed))
                    .map(|label| card_status(label, cx)),
            );
        let height = self.presentation.row_height();
        let row = list_row(
            result_id("catalog-project-row", project),
            kind,
            index,
            self.is_previewed(project),
            cx,
        )
        .min_h(height)
        .h(height)
        .py_0()
        .cursor_pointer()
        .child(art)
        .child(
            list_primary(kind, title).when(!project.summary.is_empty(), |primary| {
                primary.child(card_summary(project.summary.clone(), cx))
            }),
        )
        .when(window.viewport_size().width >= px(880.), |row| {
            row.child(Self::row_category(project, cx))
        })
        .child(Self::row_stats(project, cx))
        .child(
            h_flex()
                .flex_shrink_0()
                .max_w(relative(0.32))
                .justify_end()
                .child(self.result_action(project, Surface::Row, cx)),
        );
        self.result_interactions(row, project, cx)
    }

    pub(super) fn result_status(
        &self,
        project: &ProjectSummary,
        action: Option<InstanceAction>,
        cx: &App,
    ) -> Option<&'static str> {
        if action == Some(InstanceAction::Installed) {
            return Some(tr(cx, "content-cart.installed"));
        }
        let mut installed = self.linked_packs.iter().filter(|pack| {
            let matches = |source, id: &str| pack.provider == source && pack.project_id == id;
            matches(project.source, &project.id)
                || project
                    .counterpart
                    .as_ref()
                    .is_some_and(|(source, id)| matches(*source, id))
        });
        let first = installed.next()?;
        if first.upgrade.is_some() || installed.any(|pack| pack.upgrade.is_some()) {
            return Some(tr(cx, "discover.update-available"));
        }
        Some(tr(cx, "content-cart.installed"))
    }

    pub(super) fn keep_preview(
        &mut self,
        _: &axlauncher_ui::MouseDownEvent,
        _: &mut Window,
        _: &mut Context<'_, Self>,
    ) {
        if let Some(preview) = &mut self.preview {
            preview.keep_open = true;
        }
    }

    pub(super) fn result_interactions(
        &self,
        result: Stateful<Div>,
        project: &ProjectSummary,
        cx: &Context<'_, Self>,
    ) -> AnyElement {
        let project = Rc::new(project.clone());
        let preview = project.clone();
        let open = Rc::new(cx.listener(move |view, _: &ClickEvent, window, cx| {
            let name = primary_name(&preview, cx).to_owned();
            view.open_preview(PreviewOrigin::of(&preview, name), window, cx);
        }));
        let click = open.clone();
        let command = self.result_command(&project);
        let target = self.cart_key();
        let install_project = project.clone();
        let run = Rc::new(cx.listener(move |view, _: &ClickEvent, window, cx| {
            view.run_result_command(&install_project, command, target.as_ref(), window, cx);
        }));
        result
            .on_mouse_down(MouseButton::Left, cx.listener(Self::keep_preview))
            .on_click(move |event, window, cx| click(event, window, cx))
            .context_menu(move |menu, _, cx| {
                let (label, icon, enabled) = command.appearance(cx);
                let run = run.clone();
                let install = PopupMenuItem::new(label)
                    .icon(icon)
                    .disabled(!enabled)
                    .on_click(move |event, window, cx| run(event, window, cx));
                let open = open.clone();
                let details = PopupMenuItem::new(tr(cx, "discover.view-details"))
                    .icon(DesignIcon::ArrowRight)
                    .on_click(move |event, window, cx| open(event, window, cx));
                let menu = menu.min_w(px(200.)).item(install).item(details);
                links::link_items(menu, &project, cx)
            })
            .into_any_element()
    }

    pub(super) fn is_previewed(&self, project: &ProjectSummary) -> bool {
        self.preview
            .as_ref()
            .is_some_and(|preview| !preview.closing && preview.origin.is(project))
    }

    fn result_command(&self, project: &ProjectSummary) -> ResultCommand {
        if self.instance_search().is_none() && project.kinds.contains(&ProjectKind::Modpack) {
            return ResultCommand::Pack {
                enabled: self.paths.is_some() || project.source == Provider::BbsMc,
            };
        }
        self.instance_action(project)
            .map_or(ResultCommand::Download, ResultCommand::Instance)
    }

    pub(super) fn result_action(
        &self,
        project: &ProjectSummary,
        surface: Surface,
        cx: &Context<'_, Self>,
    ) -> AnyElement {
        let command = self.result_command(project);
        let namespace = match command {
            ResultCommand::Pack { .. } => "catalog-install-pack",
            _ => "catalog-project-action",
        };
        let id = result_id(namespace, project);
        let (label, icon, enabled) = command.appearance(cx);
        let shape = |button: axlauncher_ui::Button| match surface {
            Surface::Row => button.min_w(ROW_ACTION_WIDTH),
            Surface::Card => button,
        };
        if command == ResultCommand::Instance(InstanceAction::Installed) {
            let installed = card_action_shape(installed_content_button(id, label, cx));
            return shape(installed).into_any_element();
        }
        let picked = matches!(
            command,
            ResultCommand::Instance(InstanceAction::Available { selected: true })
        );
        let emphasized =
            enabled && !picked && command != ResultCommand::Instance(InstanceAction::Retry);
        let project = project.clone();
        let target = self.cart_key();
        shape(card_action(id, emphasized, cx))
            .icon(icon)
            .label(if picked {
                tr(cx, "discover.picked")
            } else {
                label
            })
            .accessibility_label(label)
            .disabled(!enabled)
            .on_click(cx.listener(move |view, _, window, cx| {
                cx.stop_propagation();
                view.run_result_command(&project, command, target.as_ref(), window, cx);
            }))
            .into_any_element()
    }

    fn run_result_command(
        &mut self,
        project: &ProjectSummary,
        command: ResultCommand,
        target: Option<&crate::content_cart::CartKey>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if self.cart_key().as_ref() != target || command != self.result_command(project) {
            return;
        }
        match command {
            ResultCommand::Instance(InstanceAction::Retry) => self.retry_installation_check(cx),
            ResultCommand::Instance(InstanceAction::Available { .. }) => {
                self.toggle_selection(project, cx)
            }
            ResultCommand::Pack { enabled: true } => self.install_result_pack(project, window, cx),
            ResultCommand::Download => self.open_download_dialog(project, window, cx),
            _ => {}
        }
    }

    fn install_result_pack(
        &self,
        project: &ProjectSummary,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let pack = CatalogProject {
            provider: project.source,
            project_id: project.id.clone(),
            preferred: None,
            alternatives: project.counterpart.clone(),
            name: primary_name(project, cx).to_owned(),
        };
        if pack.provider == Provider::BbsMc {
            let versions = cx.new(|_| CatalogVersions::new(&pack, None, self.events.clone()));
            versions.update(cx, CatalogVersions::load);
            super::bbsmc_download::show_download_links(pack.name, versions, window, cx);
        } else {
            cx.emit(DiscoverEvent::OpenModpackInstall(Box::new(pack)));
        }
    }

    fn row_category(project: &ProjectSummary, cx: &App) -> Div {
        let label = category_labels(&project.categories, cx).into_iter().next();
        category_column().children(label.map(|label| {
            let id = result_id("catalog-project-category", project);
            tag(id, TagKind::Neutral, label, cx).max_w_full()
        }))
    }

    fn row_stats(project: &ProjectSummary, cx: &App) -> Div {
        stats_column().children(result_stats(project, cx).into_iter().map(|(icon, value)| {
            div()
                .flex_1()
                .min_w_0()
                .children(value.map(|value| card_stat(icon, value, cx)))
        }))
    }
}

pub(super) fn list_surface(rows: Vec<AnyElement>, cx: &App) -> AnyElement {
    v_flex()
        .w_full()
        .overflow_hidden()
        .rounded(LIST_RADIUS)
        .shadow(axlauncher_ui::panel_shadow(cx))
        .children(rows)
        .into_any_element()
}

pub(super) fn category_column() -> Div {
    div()
        .w(relative(0.105))
        .max_w(CATEGORY_WIDTH)
        .flex_shrink_0()
}

pub(super) fn stats_column() -> Div {
    h_flex()
        .w(relative(0.25))
        .min_w(STATS_MIN_WIDTH)
        .max_w(STATS_WIDTH)
        .flex_shrink_0()
}

pub(super) fn result_id(namespace: &str, project: &ProjectSummary) -> ElementId {
    let source = provider_label(project.source);
    ElementId::Name(format!("{namespace}:{source}:{}", project.id).into())
}

#[cfg(test)]
#[path = "../../../../../tests/frontend/app/src/discover/view/results.rs"]
mod tests;
