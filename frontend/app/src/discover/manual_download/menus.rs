// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! The download dialog's menus: game version and loader choices, and the
//! instances the project can be installed into.

use std::rc::Rc;

use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    Anchor, AnyElement, App, Button, DesignIcon, ElementId, IntoElement, QuietMenu, QuietMenuItem,
    Skeleton, Window, WindowExt, quiet_dropdown,
};

use crate::i18n::tr;

pub(super) type Choose = dyn Fn(usize, &mut Window, &mut App);

/// Height of the release card while the first page of versions loads.
const RELEASE_PLACEHOLDER_HEIGHT: axlauncher_ui::Pixels = axlauncher_ui::px(84.);
/// Long version lists scroll inside the menu instead of leaving the window.
const OPTION_MENU_HEIGHT: axlauncher_ui::Pixels = axlauncher_ui::px(320.);

/// A checked menu of plain string choices, such as game versions or loaders.
pub(super) fn option_menu(
    trigger: Button,
    options: Vec<String>,
    selected: Option<String>,
    pick: Rc<dyn Fn(&String, &mut Window, &mut App)>,
    loaders: bool,
) -> AnyElement {
    quiet_dropdown(
        trigger,
        Anchor::TopLeft,
        options.is_empty(),
        move |menu, _, _| {
            let menu = menu.scrollable(true).max_h(OPTION_MENU_HEIGHT);
            options.iter().fold(menu, |menu, option| {
                menu.item(option_item(option, selected.as_deref(), &pick, loaders))
            })
        },
    )
}

/// One version or loader choice; loaders show their product name.
pub(super) fn option_item(
    option: &str,
    selected: Option<&str>,
    pick: &Rc<dyn Fn(&String, &mut Window, &mut App)>,
    loaders: bool,
) -> QuietMenuItem {
    let label = if loaders {
        super::super::instance::loader_label(option).to_owned()
    } else {
        option.to_owned()
    };
    let (pick, value) = (pick.clone(), option.to_owned());
    QuietMenuItem::new(label)
        .checked(selected == Some(option))
        .on_click(move |window, cx| pick(&value, window, cx))
}

pub(super) fn release_placeholder() -> AnyElement {
    Skeleton::new()
        .h(RELEASE_PLACEHOLDER_HEIGHT)
        .rounded_xl()
        .into_any_element()
}

/// Carries the project into the chosen instance and closes the dialog.
pub(super) fn choose_instance(
    discover: &axlauncher_ui::WeakEntity<super::super::Discover>,
    project: &axlauncher_core::desktop::content_catalog::ProjectSummary,
    index: usize,
    window: &mut Window,
    cx: &mut App,
) {
    let chosen = discover.update(cx, |view, cx| {
        view.choose_target(index, Some(project), window, cx)
    });
    if let Err(error) = chosen {
        tracing::debug!(%error, "Discover closed before the instance was chosen");
    }
    window.close_dialog(cx);
}

pub(super) fn manage_instances(
    discover: &axlauncher_ui::WeakEntity<super::super::Discover>,
    window: &mut Window,
    cx: &mut App,
) {
    window.close_dialog(cx);
    let managed = discover.update(cx, |_, cx| {
        cx.emit(super::super::DiscoverEvent::ManageInstances)
    });
    if let Err(error) = managed {
        tracing::debug!(%error, "Discover closed before managing instances");
    }
}

pub(super) fn choices_menu(
    mut menu: QuietMenu,
    choices: &[(String, String, bool)],
    mod_kind: bool,
    choose: &Rc<Choose>,
    manage: &Rc<dyn Fn(&mut Window, &mut App)>,
    cx: &App,
) -> QuietMenu {
    menu = menu.section(tr(cx, "discover.target.section"));
    if choices.is_empty() {
        menu = menu.item(QuietMenuItem::new(tr(cx, "discover.target.empty")).disabled(true));
    }
    for (index, (name, detail, vanilla)) in choices.iter().enumerate() {
        let unavailable = mod_kind && *vanilla;
        let subtitle = if unavailable {
            tr(cx, "discover.target.needs-loader").to_owned()
        } else {
            detail.clone()
        };
        let choose = choose.clone();
        menu = menu.item(
            QuietMenuItem::new(name.clone())
                .id(ElementId::named_usize("discover-download-choice", index))
                .subtitle(subtitle)
                .icon(DesignIcon::Box)
                .disabled(unavailable)
                .on_click(move |window, cx| choose(index, window, cx)),
        );
    }
    let manage = manage.clone();
    menu.separator().item(
        QuietMenuItem::new(tr(cx, "discover.target.manage"))
            .icon(DesignIcon::LibraryBig)
            .on_click(move |window, cx| manage(window, cx)),
    )
}
