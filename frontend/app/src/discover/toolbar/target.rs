// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! The install target at the end of the search row: the single place to
//! choose an instance, carry a previewed project into it, or return to
//! downloading files without an instance.

use std::rc::Rc;

use axlauncher_core::desktop::content::ContentInstance;
use axlauncher_core::desktop::content_catalog::{ProjectKind, ProjectSummary};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, Anchor, AnyElement, App, Button, ButtonVariants, ConfirmationKind, Context,
    DesignIcon, FontWeight, Icon, QuietMenu, QuietMenuItem, SurfaceLevels, Window, control_shadow,
    div, h_flex, open_quiet_confirmation, px, quiet_dropdown, v_flex,
};

use super::instance::{InstanceChoice, InstanceSearch, loader_label};
use super::presentation::{CAPTION_TEXT, CONTROL_HEIGHT, CONTROL_TEXT, SEARCH_HEIGHT};
use super::{Discover, instance};
use crate::i18n::{interpolate, tr};

/// Loader kinds that cannot run mods, so a mod has nowhere to go.
const VANILLA: &str = "vanilla";
/// Wide enough for an instance name beside its version and loader.
const MENU_WIDTH: axlauncher_ui::Pixels = axlauncher_ui::px(280.);

type Choose = dyn Fn(&ContentInstance, &mut Window, &mut App);

impl Discover {
    /// The target selector in the search row.
    pub(super) fn render_target(&self, cx: &Context<'_, Self>) -> AnyElement {
        let new_instance = self.kind(cx) == ProjectKind::Modpack;
        let (title, caption, icon, hint) = match self.current_choice() {
            Some(choice) => (
                choice.name.as_str(),
                tr(cx, "discover.target.section"),
                DesignIcon::Box,
                interpolate(
                    tr(cx, "discover.target.install-to"),
                    &[("version", &choice.version), ("loader", &choice.loader)],
                ),
            ),
            None if new_instance => (
                tr(cx, "discover.target.new"),
                tr(cx, "discover.target.install-as"),
                DesignIcon::FolderPlus,
                tr(cx, "discover.kind.modpack").to_owned(),
            ),
            None => (
                tr(cx, "discover.target.none"),
                tr(cx, "discover.target.section"),
                DesignIcon::Boxes,
                tr(cx, "discover.target.none-hint").to_owned(),
            ),
        };
        let trigger = target_trigger(title, caption, icon, cx).tooltip(format!("{title} · {hint}"));
        let choose: Rc<Choose> = Rc::new(cx.listener(Self::choose_instance));
        self.target_dropdown(trigger, Anchor::TopLeft, choose, cx)
    }

    fn choose_instance(
        &mut self,
        instance: &ContentInstance,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if let Some(index) = self
            .instance_choices()
            .iter()
            .position(|choice| &choice.instance == instance)
        {
            self.choose_target(index, None, window, cx);
        }
    }

    /// A target menu on `trigger` whose choices run `choose`.
    pub(super) fn target_dropdown(
        &self,
        trigger: axlauncher_ui::Button,
        anchor: Anchor,
        choose: Rc<Choose>,
        cx: &Context<'_, Self>,
    ) -> AnyElement {
        let owner = cx.entity();
        let manage = cx.listener(|_, _: &(), _, cx| cx.emit(super::DiscoverEvent::ManageInstances));
        let manage: Rc<dyn Fn(&mut Window, &mut App)> =
            Rc::new(move |window, cx| manage(&(), window, cx));
        let request = cx.listener(|view, _: &(), window, cx| view.request_unbind(window, cx));
        let unbind: Rc<dyn Fn(&mut Window, &mut App)> =
            Rc::new(move |window, cx| request(&(), window, cx));
        quiet_dropdown(trigger, anchor, false, move |menu, _, cx| {
            let view = owner.read(cx);
            target_menu(
                menu,
                TargetMenu {
                    choices: view.instance_choices(),
                    current: view.current_choice().map(|choice| &choice.instance),
                    kind: view.toolbar_kind(cx),
                    new_instance: view.kind(cx) == ProjectKind::Modpack,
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
        let kind = self.toolbar_kind(cx);
        if !accepts_target(kind, &choice.loader_kind) {
            return;
        }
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
        self.open_instance(source.prefer(destination_kind(kind)), window, cx);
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
        let expected = self.cart_key();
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
            move |window, cx| Self::unbind_confirmed(&entity, expected.as_ref(), window, cx),
        );
    }

    fn unbind_confirmed(
        entity: &axlauncher_ui::WeakEntity<Self>,
        expected: Option<&crate::content_cart::CartKey>,
        window: &mut Window,
        cx: &mut App,
    ) {
        let left = entity.update(cx, |view, cx| view.unbind_if_current(expected, window, cx));
        if let Err(error) = left {
            tracing::debug!(%error, "Discover closed before leaving the instance");
        }
    }

    fn unbind_if_current(
        &mut self,
        expected: Option<&crate::content_cart::CartKey>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if self.cart_key().as_ref() != expected {
            return;
        }
        self.change_cart(cx, |cart, key| cart.clear(key));
        self.unbind(window, cx);
    }

    fn unbind(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.open_catalog(cx);
        self.submit(window, cx);
    }
}

fn target_trigger(title: &str, caption: &'static str, icon: DesignIcon, cx: &App) -> Button {
    let art = h_flex()
        .size(CONTROL_HEIGHT)
        .flex_shrink_0()
        .justify_center()
        .rounded(px(14.))
        .bg(cx.theme().muted)
        .child(Icon::new(icon).size_4());
    let text = v_flex()
        .min_w_0()
        .child(
            div()
                .text_size(CAPTION_TEXT)
                .line_height(px(14.))
                .text_color(cx.theme().muted_foreground)
                .child(caption),
        )
        .child(
            div()
                .truncate()
                .text_size(CONTROL_TEXT)
                .line_height(px(18.))
                .font_weight(FontWeight::BOLD)
                .child(title.to_owned()),
        );
    Button::new("discover-target")
        .ghost()
        .h(SEARCH_HEIGHT)
        .max_w(px(228.))
        .rounded_full()
        .pl(px(6.))
        .pr_4()
        .bg(SurfaceLevels::current(cx).card)
        .shadow(control_shadow(cx))
        .accessibility_label(format!("{caption} · {title}"))
        .child(h_flex().min_w_0().gap_2().child(art).child(text))
}

pub(super) fn destination_kind(kind: ProjectKind) -> ProjectKind {
    match kind {
        ProjectKind::Modpack => ProjectKind::Mod,
        other => other,
    }
}

pub(super) fn accepts_target(kind: ProjectKind, loader: &str) -> bool {
    destination_kind(kind) != ProjectKind::Mod || loader != VANILLA
}

struct TargetMenu<'a> {
    choices: &'a [InstanceChoice],
    current: Option<&'a ContentInstance>,
    kind: ProjectKind,
    new_instance: bool,
}

fn target_menu(
    mut menu: QuietMenu,
    target: TargetMenu<'_>,
    choose: &Rc<Choose>,
    unbind: &Rc<dyn Fn(&mut Window, &mut App)>,
    manage: &Rc<dyn Fn(&mut Window, &mut App)>,
    cx: &App,
) -> QuietMenu {
    let (label, icon) = if target.new_instance {
        ("discover.target.new", DesignIcon::FolderPlus)
    } else {
        ("discover.target.unbind", DesignIcon::Download)
    };
    let unbind = unbind.clone();
    let bound = target.current.is_some();
    menu = menu
        .min_w(MENU_WIDTH)
        .scrollable(true)
        .item(
            QuietMenuItem::new(tr(cx, label))
                .id("discover-target-catalog")
                .icon(icon)
                .checked(!bound)
                .on_click(move |window, cx| {
                    if bound {
                        unbind(window, cx);
                    }
                }),
        )
        .section(tr(cx, "discover.target.section"));
    if target.choices.is_empty() {
        menu = menu.item(QuietMenuItem::new(tr(cx, "discover.target.empty")).disabled(true));
    }
    for choice in target.choices {
        let unavailable = !accepts_target(target.kind, &choice.loader_kind);
        let detail = if unavailable {
            tr(cx, "discover.target.needs-loader").to_owned()
        } else {
            format!("{} · {}", choice.version, loader_label(&choice.loader_kind))
        };
        let choose = choose.clone();
        let instance = choice.instance.clone();
        let Some(key) = instance.key() else { continue };
        let item = QuietMenuItem::new(format!("{} · {detail}", choice.name))
            .id(format!("discover-target-choice-{:?}", key.id()))
            .icon(DesignIcon::Box)
            .checked(target.current == Some(&choice.instance))
            .disabled(unavailable)
            .on_click(move |window, cx| choose(&instance, window, cx));
        menu = menu.item(item);
    }
    let manage = manage.clone();
    menu.separator().item(
        QuietMenuItem::new(tr(cx, "discover.target.manage"))
            .icon(DesignIcon::LibraryBig)
            .on_click(move |window, cx| manage(window, cx)),
    )
}
