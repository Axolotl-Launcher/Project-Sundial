// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Opens the download dialog for a project while no instance is chosen.

use std::rc::Rc;

use axlauncher_core::desktop::content_catalog::{ProjectKind, ProjectSummary};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, Anchor, AnyElement, App, AppContext, Context, DesignIcon, ElementId, Entity, Icon,
    QuietMenu, QuietMenuItem, WeakEntity, Window, WindowExt, captioned_rule, cart_art,
    choice_trigger, h_flex, open_quiet_dialog, px, quiet_dropdown, v_flex,
};

use super::super::project_icon::icon_image;
use super::super::project_labels::primary_name;
use super::super::{Discover, DiscoverEvent};
use super::manual_download::ManualDownload;
use crate::i18n::{interpolate, tr};

/// Wide enough for the game version and loader side by side, as in the reference.
const DIALOG_WIDTH: axlauncher_ui::Pixels = px(620.);

impl Discover {
    pub(in crate::discover) fn open_download_dialog(
        &self,
        project: &ProjectSummary,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let name = primary_name(project, cx).to_owned();
        let context = (self.events.clone(), self.paths.clone(), self.images.clone());
        let discover = cx.weak_entity();
        let title_name = name.clone();
        let images = self.images.clone();
        let body = cx.new(|cx| {
            let mut view = ManualDownload::new(project.source, project.id.clone(), name, context);
            view.load_page(cx);
            view
        });
        let project = Rc::new(project.clone());
        open_quiet_dialog(window, cx, move |surface, window, cx| {
            let icon = icon_image(project.icon_url.as_deref(), &images, window, cx);
            let title = h_flex()
                .gap_3()
                .child(cart_art(cx).child(icon))
                .child(interpolate(
                    tr(cx, "discover.download-dialog.title"),
                    &[("name", &title_name)],
                ));
            let content = v_flex()
                .w_full()
                .gap_4()
                .child(captioned_rule(
                    tr(cx, "discover.download-dialog.install"),
                    cx,
                ))
                .child(Self::download_target(
                    discover.clone(),
                    Rc::clone(&project),
                    body.clone(),
                    cx,
                ))
                .child(super::muted(
                    tr(cx, "discover.download-dialog.install-hint"),
                    cx,
                ))
                .child(body.clone());
            let dismiss = body.clone();
            surface
                .width(DIALOG_WIDTH)
                .title(title)
                .on_close(move |_, _, cx| dismiss.update(cx, ManualDownload::dismiss))
                .child(content)
        });
    }

    fn download_target(
        discover: WeakEntity<Self>,
        project: Rc<ProjectSummary>,
        body: Entity<ManualDownload>,
        cx: &App,
    ) -> AnyElement {
        let trigger = choice_trigger(
            "discover-download-target",
            Icon::new(DesignIcon::Boxes).text_color(cx.theme().primary),
            tr(cx, "discover.target.choose"),
            cx,
        );
        quiet_dropdown(trigger, Anchor::TopLeft, false, move |menu, _, cx| {
            Self::download_target_menu(menu, &discover, &project, &body, cx)
        })
    }

    fn download_target_menu(
        mut menu: QuietMenu,
        discover: &WeakEntity<Self>,
        project: &Rc<ProjectSummary>,
        body: &Entity<ManualDownload>,
        cx: &App,
    ) -> QuietMenu {
        let choices = discover
            .upgrade()
            .map(|view| view.read(cx).instance_choice_rows())
            .unwrap_or_default();
        menu = menu.section(tr(cx, "discover.target.section"));
        if choices.is_empty() {
            menu = menu.item(QuietMenuItem::new(tr(cx, "discover.target.empty")).disabled(true));
        }
        for (index, choice) in choices.into_iter().enumerate() {
            let item = Self::download_target_item(
                discover.clone(),
                Rc::clone(project),
                body.clone(),
                index,
                choice,
                cx,
            );
            menu = menu.item(item);
        }
        let manager = discover.clone();
        let dismiss = body.clone();
        let manage =
            QuietMenuItem::new(tr(cx, "discover.target.manage")).icon(DesignIcon::LibraryBig);
        menu.separator().item(manage.on_click(move |window, cx| {
            dismiss.update(cx, ManualDownload::dismiss);
            window.close_dialog(cx);
            let managed = manager.update(cx, |_, cx| cx.emit(DiscoverEvent::ManageInstances));
            managed.unwrap_or_else(
                |error| tracing::debug!(%error, "Discover closed before managing instances"),
            );
        }))
    }

    fn download_target_item(
        target: WeakEntity<Self>,
        project: Rc<ProjectSummary>,
        body: Entity<ManualDownload>,
        index: usize,
        (name, detail, vanilla): (String, String, bool),
        cx: &App,
    ) -> QuietMenuItem {
        let unavailable = project.kinds.contains(&ProjectKind::Mod) && vanilla;
        let subtitle = if unavailable {
            tr(cx, "discover.target.needs-loader").to_owned()
        } else {
            detail
        };
        let item = QuietMenuItem::new(name)
            .id(ElementId::named_usize("discover-download-choice", index))
            .subtitle(subtitle)
            .icon(DesignIcon::Box)
            .disabled(unavailable);
        item.on_click(move |window, cx| {
            body.update(cx, ManualDownload::dismiss);
            let carried = Some(project.as_ref());
            target
                .update(cx, |view, cx| view.choose_target(index, carried, window, cx))
                .unwrap_or_else(
                    |error| tracing::debug!(%error, "Discover closed before the instance was chosen"),
                );
            window.close_dialog(cx);
        })
    }
}
