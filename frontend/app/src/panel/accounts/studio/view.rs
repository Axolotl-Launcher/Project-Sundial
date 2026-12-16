// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! A fixed model stage beside a scrolling set of skin and equipment choices.
use std::collections::HashMap;
use std::sync::{Arc, LazyLock};

use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, App, Button, Context, DesignIcon, Div, FontWeight, Icon, IntoElement, PageLayout,
    Render, RenderImage, ScrollableElement, SurfaceLevels, Window, div, h_flex, img,
    library::{self, Tone},
    px, v_flex,
};

use super::{
    Skin, Studio,
    armor::{self, INLAYS, METALS, PATTERNS, SLOTS},
    texture,
};
use crate::i18n::tr;

static ICONS: LazyLock<HashMap<String, Arc<RenderImage>>> = LazyLock::new(|| {
    let mut icons = HashMap::new();
    for path in texture::art_paths() {
        if let Some(image) = texture::bundled(&path) {
            icons.insert(path, texture::icon(&image));
        }
    }
    for name in texture::NAMES {
        icons.insert(name.to_owned(), Skin::preset(name, false).head());
    }
    icons
});

impl Render for Studio {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let layout = PageLayout::new(window);
        let inset = layout.inset();
        let controls = v_flex()
            .id("appearance-controls")
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_y_scrollbar()
            .child(
                v_flex()
                    .w_full()
                    .flex_shrink_0()
                    .pr(inset)
                    .pb_4()
                    .gap_3()
                    .child(self.skin_options(cx))
                    .child(self.armor_options(cx)),
            );
        h_flex()
            .w_full()
            .flex_1()
            .min_h_0()
            .items_start()
            .pl(inset)
            .gap_4()
            .child(
                v_flex()
                    .h_full()
                    .w((layout.content_width() * 0.44).min(px(620.)))
                    .pb_4()
                    .flex_shrink_0()
                    .child(self.stage(cx)),
            )
            .child(controls)
    }
}

impl Studio {
    fn skin_options(&self, cx: &Context<'_, Self>) -> Div {
        let restore = library::button("restore-skin", Tone::Subtle, cx)
            .label(tr(cx, "studio.current"))
            .on_click(cx.listener(|studio, _, _, cx| {
                studio.preset = None;
                studio.skin = studio.account.clone();
                studio.redraw(cx);
            }));
        let mut grid = choices();
        for name in texture::NAMES {
            let selected = self.preset == Some(name);
            let button = option(format!("skin-{name}"), name, name, selected, cx).on_click(
                cx.listener(move |studio, _, _, cx| studio.try_skin(name, studio.skin.slim, cx)),
            );
            grid = grid.child(button);
        }
        let mut model = library::track(cx);
        let name = self.preset.unwrap_or("Steve");
        for (key, slim) in [("studio.classic", false), ("studio.slim", true)] {
            model = model.child(
                library::choice(key, self.skin.slim == slim, cx)
                    .label(tr(cx, key))
                    .on_click(cx.listener(move |studio, _, _, cx| studio.try_skin(name, slim, cx))),
            );
        }
        card(cx)
            .child(
                h_flex()
                    .justify_between()
                    .flex_wrap()
                    .gap_2()
                    .child(title("studio.skins", cx))
                    .when(self.preset.is_some(), |row| row.child(restore)),
            )
            .child(grid)
            .when(self.preset.is_some(), |panel| {
                panel.child(h_flex().child(model))
            })
    }

    fn try_skin(&mut self, name: &'static str, slim: bool, cx: &mut Context<'_, Self>) {
        self.preset = Some(name);
        self.skin = Arc::new(Skin::preset(name, slim));
        self.redraw(cx);
    }

    fn choose_slot(&mut self, index: usize, cx: &mut Context<'_, Self>) {
        self.slot = index;
        cx.notify();
    }

    fn armor_options(&self, cx: &Context<'_, Self>) -> Div {
        let piece = self.equipment.pieces[self.slot];
        let mut slots = choices();
        for (index, slot) in SLOTS.into_iter().enumerate() {
            let material = self.equipment.pieces[index].material;
            slots = slots.child(
                option(
                    format!("slot-{slot}"),
                    tr(cx, armor::label(slot)),
                    &armor::item(slot, material),
                    index == self.slot,
                    cx,
                )
                .on_click(cx.listener(move |studio, _, _, cx| studio.choose_slot(index, cx))),
            );
        }
        let clear = library::button("clear-armor", Tone::Subtle, cx)
            .debug_selector(|| "clear-armor".into())
            .label(tr(cx, "studio.clear"))
            .on_click(cx.listener(|studio, _, _, cx| {
                studio.equipment = Arc::default();
                studio.redraw(cx);
            }));
        let equipped = self
            .equipment
            .pieces
            .iter()
            .any(|item| item.material.is_some());
        card(cx)
            .child(
                h_flex()
                    .justify_between()
                    .gap_2()
                    .flex_wrap()
                    .min_h(px(36.))
                    .child(title("studio.armor", cx))
                    .when(equipped, |row| row.child(clear)),
            )
            .child(slots)
            .child(self.group(Group::Material, cx))
            .when(piece.material.is_some(), |panel| {
                panel.child(self.group(Group::Pattern, cx))
            })
            .when(
                piece.material.is_some() && piece.pattern.is_some(),
                |panel| panel.child(self.group(Group::Inlay, cx)),
            )
    }

    fn group(&self, group: Group, cx: &Context<'_, Self>) -> Div {
        let slot = SLOTS[self.slot];
        let piece = self.equipment.pieces[self.slot];
        let (key, values, active): (_, &[&'static str], _) = match group {
            Group::Material => (armor::label(slot), &METALS, piece.material),
            Group::Pattern => ("studio.pattern", &PATTERNS, piece.pattern),
            Group::Inlay => ("studio.inlay", &INLAYS, Some(piece.inlay)),
        };
        let mut grid = choices();
        let clear = (!matches!(group, Group::Inlay)).then_some("none");
        let options = clear.into_iter().chain(values.iter().copied());
        for name in options.filter(|name| *name != "turtle" || self.slot == 0) {
            let value = (name != "none").then_some(name);
            let path = match group {
                Group::Material => armor::item(slot, value),
                Group::Pattern => format!("item/{name}_armor_trim_smithing_template.png"),
                Group::Inlay => armor::ingredient(name),
            };
            let id = format!("{key}-{name}");
            let button = option(id, tr(cx, armor::label(name)), &path, active == value, cx)
                .on_click(cx.listener(move |studio, _, _, cx| studio.equip(group, name, cx)));
            grid = grid.child(button);
        }
        v_flex()
            .gap_2()
            .child(
                h_flex().gap_2().text_sm().child(tr(cx, key)).child(
                    div()
                        .text_color(cx.theme().muted_foreground)
                        .child(tr(cx, armor::label(active.unwrap_or("none")))),
                ),
            )
            .child(grid)
    }

    fn equip(&mut self, group: Group, name: &'static str, cx: &mut Context<'_, Self>) {
        let value = (name != "none").then_some(name);
        let mut next = self.equipment.pieces[self.slot];
        match group {
            Group::Material => next.material = value,
            Group::Pattern => next.pattern = value,
            Group::Inlay => next.inlay = name,
        }
        Arc::make_mut(&mut self.equipment).equip(self.slot, next);
        self.redraw(cx);
    }
}

#[derive(Clone, Copy)]
enum Group {
    Material,
    Pattern,
    Inlay,
}

fn choices() -> Div {
    h_flex().w_full().flex_wrap().gap(px(6.))
}

fn card(cx: &App) -> Div {
    v_flex()
        .rounded(px(16.))
        .bg(library::surface(cx))
        .gap_3()
        .p_4()
        .w_full()
        .flex_shrink_0()
}

fn title(key: &'static str, cx: &App) -> Div {
    div()
        .text_base()
        .font_weight(FontWeight::SEMIBOLD)
        .child(tr(cx, key))
}

fn option(id: String, name: &'static str, path: &str, selected: bool, cx: &App) -> Button {
    let levels = SurfaceLevels::current(cx);
    let art = match ICONS.get(path) {
        Some(image) => img(image.clone()).size(px(26.)).into_any_element(),
        None => Icon::new(DesignIcon::Ban).into_any_element(),
    };
    library::button(id.clone(), Tone::Subtle, cx)
        .size(px(40.))
        .px_0()
        .py_0()
        .flex_shrink_0()
        .border_1()
        .border_color(axlauncher_ui::rgba(0))
        .when(selected, |button| {
            button
                .bg(levels.accent_soft)
                .border_color(levels.accent_text)
        })
        .toggled(selected)
        .tooltip(name)
        .accessibility_label(name)
        .debug_selector(move || id)
        .child(art)
}
