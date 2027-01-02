// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use crate::i18n::tr;
use axlauncher_core::desktop::content::ResourceKind;
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    Anchor, AnyElement, App, Context, DesignIcon, Entity, Focusable, InputState, KeyDownEvent,
    QuietMenuItem, Window, div,
    library::{self, Tone},
    px, quiet_dropdown, search_input,
};

pub(super) fn content_kind(
    selected: Option<ResourceKind>,
    include_schematics: bool,
    apply: impl Fn(&Option<ResourceKind>, &mut Window, &mut App) + 'static,
    cx: &App,
) -> AnyElement {
    let kinds = [
        (Some(ResourceKind::Mod), "library.mods"),
        (
            Some(ResourceKind::ResourcePack),
            "discover.kind.resource-pack",
        ),
        (Some(ResourceKind::ShaderPack), "discover.kind.shader"),
        (Some(ResourceKind::DataPack), "discover.kind.data-pack"),
        (Some(ResourceKind::Schematic), "library.schematics"),
        (None, "library.all"),
    ]
    .into_iter()
    .filter(|(kind, _)| include_schematics || *kind != Some(ResourceKind::Schematic))
    .map(|(kind, key)| (kind, tr(cx, key).to_owned()))
    .collect();
    menu(
        "inventory-kind",
        DesignIcon::Puzzle,
        selected,
        kinds,
        apply,
        cx,
    )
}

pub(super) fn menu<T: Clone + PartialEq + 'static>(
    id: &'static str,
    icon: DesignIcon,
    selected: T,
    options: Vec<(T, String)>,
    apply: impl Fn(&T, &mut Window, &mut App) + 'static,
    cx: &App,
) -> AnyElement {
    let label = options
        .iter()
        .find(|(key, _)| *key == selected)
        .or_else(|| options.first())
        .map(|(_, name)| name.clone())
        .unwrap_or_default();
    let tone = if icon == DesignIcon::ArrowUpDown {
        Tone::Subtle
    } else {
        Tone::Normal
    };
    let trigger = library::button(id, tone, cx)
        .debug_selector(move || id.into())
        .icon(icon)
        .label(label.clone())
        .tooltip(label)
        .dropdown_caret(true)
        .min_w_0()
        .flex_shrink_1()
        .max_w(px(178.));
    let apply = std::rc::Rc::new(apply);
    quiet_dropdown(trigger, Anchor::TopLeft, false, move |menu, _, _| {
        options.iter().fold(
            menu.max_h(px(320.)).scrollable(true),
            |menu, (key, name)| {
                let apply = apply.clone();
                let key = key.clone();
                menu.item(
                    QuietMenuItem::new(name.clone())
                        .checked(key == selected)
                        .on_click(move |window, cx| apply(&key, window, cx)),
                )
            },
        )
    })
}

pub(super) fn search(
    input: &Entity<InputState>,
    label: &'static str,
    cx: &App,
) -> axlauncher_ui::Div {
    let hint = tr(cx, label);
    div()
        .debug_selector(move || label.into())
        .min_w_0()
        .flex_1()
        .child(
            search_input(input, false, false, cx)
                .aria_label(hint)
                .appearance(false)
                .bg(axlauncher_ui::SurfaceLevels::current(cx).card)
                .cleanable(true)
                .when(input.read(cx).value().is_empty(), |field| {
                    field.suffix(
                        div()
                            .rounded_md()
                            .px_2()
                            .py_1()
                            .bg(axlauncher_ui::SurfaceLevels::current(cx).raised)
                            .text_xs()
                            .child("/"),
                    )
                }),
        )
}

pub(super) fn shortcut<T: 'static>(
    event: &KeyDownEvent,
    input: &Entity<InputState>,
    window: &mut Window,
    cx: &mut Context<'_, T>,
) {
    if event.keystroke.key == "/"
        && !event.keystroke.modifiers.modified()
        && !input.read(cx).focus_handle(cx).is_focused(window)
    {
        input.read(cx).focus_handle(cx).focus(window, cx);
        cx.stop_propagation();
    }
}
