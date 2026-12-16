// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! The install target at the end of the search row: the single place to
//! choose an instance, carry a previewed project into it, or return to
//! downloading files without an instance.

use std::rc::Rc;

use axlauncher_core::desktop::content_catalog::{ProjectKind, ProjectSummary};
use axlauncher_ui::{
    Anchor, AnyElement, App, ConfirmationKind, Context, DesignIcon, ElementId, Icon, QuietMenu,
    QuietMenuItem, Styled, Window, open_quiet_confirmation, quiet_dropdown, target_selector,
};

use super::instance::{InstanceChoice, InstanceSearch, loader_label};
use super::{Discover, instance};
use crate::i18n::{interpolate, tr};

/// Loader kinds that cannot run mods, so a mod has nowhere to go.
const VANILLA: &str = "vanilla";
/// Wide enough for an instance name beside its version and loader.
const MENU_WIDTH: axlauncher_ui::Pixels = axlauncher_ui::px(280.);

type Choose = dyn Fn(&usize, &mut Window, &mut App);

impl Discover {
    /// The target selector in the search row.
    pub(super) fn render_target(&self, cx: &Context<'_, Self>) -> AnyElement {
        let (title, subtitle, bound) = match self.current_choice() {
            Some(choice) => (
                choice.name.clone(),
                interpolate(
                    tr(cx, "discover.target.install-to"),
                    &[("version", &choice.version), ("loader", &choice.loader)],
                ),
                true,
            ),
            None => (
                tr(cx, "discover.target.none").to_owned(),
                tr(cx, "discover.target.none-hint").to_owned(),
                false,
            ),
        };
        let art = Icon::new(if bound {
            DesignIcon::Box
        } else {
            DesignIcon::Boxes
        })
        .size_5();
        let trigger = target_selector("discover-target", art, title.clone(), subtitle, bound, cx)
            .accessibility_label(title.clone())
            .tooltip(title);
        let choose: Rc<Choose> = Rc::new(cx.listener(|view, index: &usize, window, cx| {
            view.choose_target(*index, None, window, cx);
        }));
        self.target_dropdown(trigger, Anchor::TopRight, choose, cx)
    }

    /// A target menu on `trigger` whose choices run `choose`.
    pub(super) fn target_dropdown(
        &self,
        trigger: axlauncher_ui::Button,
        anchor: Anchor,
        choose: Rc<Choose>,
        cx: &Context<'_, Self>,
    ) -> AnyElement {
        let kind = self.kind(cx);
        let choices = self.instance_choices().to_vec();
        let current = self.current_choice().map(|choice| choice.instance.clone());
        let manage = cx.listener(|_, _: &(), _, cx| cx.emit(super::DiscoverEvent::ManageInstances));
        let manage: Rc<dyn Fn(&mut Window, &mut App)> =
            Rc::new(move |window, cx| manage(&(), window, cx));
        let request = cx.listener(|view, _: &(), window, cx| view.request_unbind(window, cx));
        let unbind: Rc<dyn Fn(&mut Window, &mut App)> =
            Rc::new(move |window, cx| request(&(), window, cx));
        let bound = current.is_some();
        quiet_dropdown(trigger, anchor, false, move |menu, _, cx| {
            target_menu(
                menu,
                TargetMenu {
                    choices: &choices,
                    current: current.as_ref(),
                    kind,
                    bound,
                },
                &choose,
                &unbind,
                &manage,
                cx,
            )
        })
    }

    /// Binds Discover to an instance. A carried project is checked against
    /// the instance and added to its pending list once, never toggled off.
    pub(super) fn choose_target(
        &mut self,
        index: usize,
        project: Option<&ProjectSummary>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let Some(choice) = self.instance_choices().get(index).cloned() else {
            return;
        };
        let carried = project.and_then(|project| instance::Carried::new(project, cx));
        if self.current_choice().map(|current| &current.instance) == Some(&choice.instance) {
            self.carry(carried, cx);
            return;
        }
        let Some(service) = self.content_service.clone() else {
            return;
        };
        let Some(source) = InstanceSearch::new(choice.instance, choice.name, service) else {
            return;
        };
        let kind = match self.kind(cx) {
            ProjectKind::Modpack => ProjectKind::Mod,
            kind => kind,
        };
        self.open_instance(source.prefer(kind), window, cx);
        self.carry(carried, cx);
    }

    /// Leaves the instance to download files only. Pending projects are
    /// cleared only after the player confirms; installed files and running
    /// tasks are untouched.
    fn request_unbind(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let pending = self
            .cart_key()
            .is_some_and(|key| self.cart.entries(&key).next().is_some());
        if !pending {
            self.unbind(window, cx);
            return;
        }
        let entity = cx.weak_entity();
        let (title, description) = (
            tr(cx, "discover.target.unbind-title"),
            tr(cx, "discover.target.unbind-description"),
        );
        let actions = (
            tr(cx, "discover.cancel"),
            tr(cx, "discover.target.unbind-confirm"),
        );
        open_quiet_confirmation(
            window,
            cx,
            ConfirmationKind::Destructive,
            title,
            description,
            actions,
            move |window, cx| Self::unbind_confirmed(&entity, window, cx),
        );
    }

    fn unbind_confirmed(
        entity: &axlauncher_ui::WeakEntity<Self>,
        window: &mut Window,
        cx: &mut App,
    ) {
        let left = entity.update(cx, |view, cx| {
            view.change_cart(cx, |cart, key| cart.clear(key));
            view.unbind(window, cx);
        });
        if let Err(error) = left {
            tracing::debug!(%error, "Discover closed before leaving the instance");
        }
    }

    fn unbind(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.open_catalog(cx);
        self.submit(window, cx);
    }
}

struct TargetMenu<'a> {
    choices: &'a [InstanceChoice],
    current: Option<&'a axlauncher_core::desktop::content::ContentInstance>,
    kind: ProjectKind,
    bound: bool,
}

fn target_menu(
    mut menu: QuietMenu,
    target: TargetMenu<'_>,
    choose: &Rc<Choose>,
    unbind: &Rc<dyn Fn(&mut Window, &mut App)>,
    manage: &Rc<dyn Fn(&mut Window, &mut App)>,
    cx: &App,
) -> QuietMenu {
    menu = menu
        .min_w(MENU_WIDTH)
        .section(tr(cx, "discover.target.section"));
    if target.choices.is_empty() {
        menu = menu.item(QuietMenuItem::new(tr(cx, "discover.target.empty")).disabled(true));
    }
    for (index, choice) in target.choices.iter().enumerate() {
        let unavailable = target.kind == ProjectKind::Mod && choice.loader_kind == VANILLA;
        let subtitle = if unavailable {
            tr(cx, "discover.target.needs-loader").to_owned()
        } else {
            format!("{} · {}", choice.version, loader_label(&choice.loader_kind))
        };
        let choose = choose.clone();
        let item = QuietMenuItem::new(choice.name.clone())
            .id(ElementId::named_usize("discover-target-choice", index))
            .subtitle(subtitle)
            .icon(DesignIcon::Box)
            .checked(target.current == Some(&choice.instance))
            .disabled(unavailable)
            .on_click(move |window, cx| choose(&index, window, cx));
        menu = menu.item(item);
    }
    let manage = manage.clone();
    menu = menu.separator().item(
        QuietMenuItem::new(tr(cx, "discover.target.manage"))
            .icon(DesignIcon::LibraryBig)
            .on_click(move |window, cx| manage(window, cx)),
    );
    if target.bound {
        let unbind = unbind.clone();
        menu = menu.item(
            QuietMenuItem::new(tr(cx, "discover.target.unbind"))
                .icon(DesignIcon::Download)
                .on_click(move |window, cx| unbind(window, cx)),
        );
    }
    menu
}
