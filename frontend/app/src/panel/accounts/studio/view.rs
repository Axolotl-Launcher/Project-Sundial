// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! A fixed model stage beside a scrolling set of skin and equipment choices.
use std::collections::HashMap;
use std::sync::{Arc, LazyLock};

use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, App, Button, Context, DesignIcon, Div, FontWeight, Icon, IntoElement, QuietSwitch,
    RenderImage, SurfaceLevels, div, h_flex, img,
    library::{self, Tone},
    px, v_flex,
};

use super::{
    AccountsPanel,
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
    icons
});

impl AccountsPanel {
    /// Selects the piece to edit and brings its options into view.
    fn choose_slot(&mut self, index: usize, cx: &mut Context<'_, Self>) {
        self.appearance.slot = index;
        self.section(super::center::Section::Armor, cx);
    }

    /// The equipment slots beside the model: four pieces and the elytra.
    pub(super) fn slot_column(&self, cx: &Context<'_, Self>) -> Div {
        let editing = self.appearance.section == super::center::Section::Armor;
        let mut column = v_flex()
            .absolute()
            .left(SLOT_COLUMN_START)
            .top(px(92.))
            .bottom(px(60.))
            .justify_center()
            .gap_3();
        for (index, slot) in SLOTS.into_iter().enumerate() {
            let material = self.appearance.equipment.pieces[index].material;
            column = column.child(
                slot_cell(
                    format!("slot-{slot}"),
                    tr(cx, armor::label(slot)),
                    &armor::item(slot, material),
                    editing && index == self.appearance.slot,
                    cx,
                )
                .on_click(cx.listener(move |studio, _, _, cx| studio.choose_slot(index, cx))),
            );
        }
        let worn = self.appearance.equipment.elytra;
        let elytra = slot_cell(
            "slot-elytra".into(),
            tr(cx, "studio.elytra"),
            if worn {
                "item/elytra.png"
            } else {
                "slot/elytra.png"
            },
            worn,
            cx,
        )
        .on_click(cx.listener(move |studio, _, _, cx| studio.set_elytra(!worn, cx)));
        column.child(div().pt_5().child(elytra))
    }
    pub(super) fn armor_options(&self, cx: &Context<'_, Self>) -> Div {
        let piece = self.appearance.equipment.pieces[self.appearance.slot];
        let clear = library::button("clear-armor", Tone::Subtle, cx)
            .debug_selector(|| "clear-armor".into())
            .label(tr(cx, "studio.clear"))
            .on_click(cx.listener(|studio, _, _, cx| {
                Arc::make_mut(&mut studio.appearance.equipment).clear();
                studio.sync_armor(cx);
            }));
        let equipped = self.appearance.equipment.elytra
            || self
                .appearance
                .equipment
                .pieces
                .iter()
                .any(|item| item.material.is_some());
        card(cx)
            .child(
                h_flex()
                    .gap_4()
                    .flex_wrap()
                    .min_h(px(36.))
                    .child(title("studio.armor", cx).flex_1())
                    .child(self.elytra_toggle(cx))
                    .when(equipped, |row| row.child(clear)),
            )
            .child(self.group(Group::Material, cx))
            .when(piece.material.is_some(), |panel| {
                panel.child(self.group(Group::Pattern, cx))
            })
            .when(
                piece.material.is_some() && piece.pattern.is_some(),
                |panel| panel.child(self.group(Group::Inlay, cx)),
            )
    }

    fn elytra_toggle(&self, cx: &Context<'_, Self>) -> impl IntoElement + use<> {
        let enabled = self.appearance.equipment.elytra;
        let toggle = QuietSwitch::new("elytra", tr(cx, "studio.elytra"), enabled)
            .on_change(cx.listener(|panel, enabled, _, cx| panel.set_elytra(*enabled, cx)));
        div()
            .id("elytra-toggle")
            .debug_selector(|| "elytra-toggle".into())
            .child(toggle)
    }

    fn set_elytra(&mut self, enabled: bool, cx: &mut Context<'_, Self>) {
        Arc::make_mut(&mut self.appearance.equipment).elytra = enabled;
        if enabled {
            self.show_back(cx);
        }
        self.sync_armor(cx);
    }

    fn group(&self, group: Group, cx: &Context<'_, Self>) -> Div {
        let slot = SLOTS[self.appearance.slot];
        let piece = self.appearance.equipment.pieces[self.appearance.slot];
        let (key, values, active): (_, &[&'static str], _) = match group {
            Group::Material => (armor::label(slot), &METALS, piece.material),
            Group::Pattern => ("studio.pattern", &PATTERNS, piece.pattern),
            Group::Inlay => ("studio.inlay", &INLAYS, Some(piece.inlay)),
        };
        let mut grid = choices();
        let clear = (!matches!(group, Group::Inlay)).then_some("none");
        let options = clear.into_iter().chain(values.iter().copied());
        for name in options.filter(|name| *name != "turtle" || self.appearance.slot == 0) {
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
        let mut next = self.appearance.equipment.pieces[self.appearance.slot];
        match group {
            Group::Material => next.material = value,
            Group::Pattern => next.pattern = value,
            Group::Inlay => next.inlay = name,
        }
        Arc::make_mut(&mut self.appearance.equipment).equip(self.appearance.slot, next);
        self.sync_armor(cx);
    }
}

/// Where the slot column starts inside the stage card.
const SLOT_COLUMN_START: axlauncher_ui::Pixels = px(24.);
/// Room the stage leaves at its start for the slot column.
pub(super) const SLOT_COLUMN_SPACE: axlauncher_ui::Pixels = px(96.);

#[derive(Clone, Copy)]
enum Group {
    Material,
    Pattern,
    Inlay,
}

fn choices() -> Div {
    h_flex().w_full().flex_wrap().gap(px(10.))
}

pub(super) fn card(cx: &App) -> Div {
    v_flex()
        .rounded(px(16.))
        .bg(library::surface(cx))
        .gap_3()
        .p_4()
        .w_full()
        .flex_shrink_0()
}

pub(super) fn title(key: &'static str, cx: &App) -> Div {
    div()
        .text_base()
        .font_weight(FontWeight::SEMIBOLD)
        .child(tr(cx, key))
}

fn option(id: String, name: &'static str, path: &str, selected: bool, cx: &App) -> Button {
    option_sized(id, name, path, selected, px(32.), cx)
}

fn option_sized(
    id: String,
    name: &'static str,
    path: &str,
    selected: bool,
    art: axlauncher_ui::Pixels,
    cx: &App,
) -> Button {
    let levels = SurfaceLevels::current(cx);
    let art = match ICONS.get(path) {
        Some(image) => img(image.clone()).size(art).into_any_element(),
        None => Icon::new(DesignIcon::Ban).into_any_element(),
    };
    library::button(id.clone(), Tone::Subtle, cx)
        .size(px(52.))
        .rounded(px(14.))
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

fn slot_cell(id: String, name: &'static str, path: &str, selected: bool, cx: &App) -> Button {
    option_sized(id, name, path, selected, px(36.), cx)
        .size(px(64.))
        .rounded(px(16.))
        .when(!selected, |cell| cell.bg(SurfaceLevels::current(cx).raised))
}

pub(super) fn worn_marker(cx: &App) -> Div {
    h_flex()
        .absolute()
        .size(px(21.))
        .rounded_full()
        .bg(cx.theme().foreground)
        .justify_center()
        .child(
            Icon::new(DesignIcon::Check)
                .size(px(14.))
                .text_color(cx.theme().background),
        )
}
