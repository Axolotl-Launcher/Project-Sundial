// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::rc::Rc;

use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    Anchor, AnyElement, App, Button, IntoElement, QuietMenuItem, Skeleton, Window, quiet_dropdown,
};

const RELEASE_PLACEHOLDER_HEIGHT: axlauncher_ui::Pixels = axlauncher_ui::px(84.);
const OPTION_MENU_HEIGHT: axlauncher_ui::Pixels = axlauncher_ui::px(320.);

pub(super) fn option_menu(
    trigger: Button,
    options: Vec<String>,
    selected: Option<String>,
    pick: Rc<dyn Fn(&String, &mut Window, &mut App)>,
    loaders: bool,
    disabled: bool,
) -> AnyElement {
    quiet_dropdown(
        trigger,
        Anchor::TopLeft,
        disabled || options.is_empty(),
        move |menu, _, _| {
            let menu = menu.scrollable(true).max_h(OPTION_MENU_HEIGHT);
            options.iter().fold(menu, |menu, option| {
                menu.item(option_item(option, selected.as_deref(), &pick, loaders))
            })
        },
    )
}

pub(super) fn option_item(
    option: &str,
    selected: Option<&str>,
    pick: &Rc<dyn Fn(&String, &mut Window, &mut App)>,
    loaders: bool,
) -> QuietMenuItem {
    let label = if loaders {
        crate::discover::instance::loader_label(option).to_owned()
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
