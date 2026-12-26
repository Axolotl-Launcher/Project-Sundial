// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Create dialog: base color and the Minecraft Wiki preset gallery.

use super::{cancel_button, close_after, dialog_closed};
use crate::banner_designer::widgets::{banner_preview, color_grid, section};
use crate::banner_designer::{BannerDesigner, Dialog};
use crate::i18n::tr;
use axlauncher_core::desktop::banner_designer::{
    BANNER_PRESETS, BannerDesign, BannerPreset, BannerPresetSection, DyeColor, PRESET_SECTIONS,
};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, AnyElement, App, Context, DesignIcon, DialogFooter, Div, FontWeight, Icon,
    SurfaceLevels, WeakEntity, Window, div, open_quiet_dialog, primary_button, px, search_input,
    v_flex,
};

impl BannerDesigner {
    pub(crate) fn show_create(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        show_create_dialog(self, window, cx);
    }
}

fn show_create_dialog(
    this: &mut BannerDesigner,
    window: &mut Window,
    cx: &mut Context<'_, BannerDesigner>,
) {
    this.dialog = Some(Dialog::Create);
    this.create_color = DyeColor::White;
    this.create_collapsed = vec![
        BannerPresetSection::Uppercase,
        BannerPresetSection::Lowercase,
        BannerPresetSection::Digits,
        BannerPresetSection::Suits,
    ];
    this.create_search
        .update(cx, |input, cx| input.set_value("", window, cx));
    this.images.clear(cx);
    let view = cx.entity().downgrade();
    let closed = view.clone();
    open_quiet_dialog(window, cx, move |dialog, _, cx| {
        let closed = closed.clone();
        let Some(entity) = view.upgrade() else {
            return dialog;
        };
        let this = entity.read(cx);
        let cancel = cancel_button(
            "banner-create-cancel",
            "banner-designer.create.cancel",
            view.clone(),
            cx,
        );
        let confirm = primary_button("banner-create-confirm", false, cx)
            .icon(DesignIcon::Plus)
            .label(tr(cx, "banner-designer.create.confirm"))
            .on_click({
                let view = view.clone();
                move |_, window, cx| confirm_create(&view, window, cx)
            });
        dialog
            .title(tr(cx, "banner-designer.create.title"))
            .w(px(736.))
            .child(create_body(this, view.clone(), cx))
            .footer(DialogFooter::new().child(cancel).child(confirm))
            .on_close(move |_, _, cx| dialog_closed(&closed, cx))
    });
}

fn confirm_create(view: &WeakEntity<BannerDesigner>, window: &mut Window, cx: &mut App) {
    close_after(view, window, cx, |this, cx| {
        let design = BannerDesign::new(this.create_color);
        this.open_design(design, cx);
    });
}

fn create_body(this: &BannerDesigner, view: WeakEntity<BannerDesigner>, cx: &App) -> Div {
    let color_view = view.clone();
    v_flex()
        .gap_5()
        .child(
            div()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child(tr(cx, "banner-designer.create.description")),
        )
        .child(
            section("banner-designer.create.base-color", cx).child(color_grid(
                "banner-create-color",
                this.create_color,
                move |color, _, cx| set_create_color(&color_view, color, cx),
                cx,
            )),
        )
        .child(
            section("banner-designer.create.presets", cx)
                .child(
                    search_input(&this.create_search, false, false, cx)
                        .id("banner-preset-search")
                        .w_full(),
                )
                .child(preset_gallery(this, view, cx)),
        )
}

fn set_create_color(view: &WeakEntity<BannerDesigner>, color: DyeColor, cx: &mut App) {
    if let Some(entity) = view.upgrade() {
        entity.update(cx, |this, cx| {
            this.create_color = color;
            cx.notify();
        });
    }
}

fn preset_gallery(this: &BannerDesigner, view: WeakEntity<BannerDesigner>, cx: &App) -> Div {
    let query = this.create_search.read(cx).value().trim().to_lowercase();
    let mut col = v_flex().gap_3();
    let mut any = false;
    for section in PRESET_SECTIONS {
        let entries = BANNER_PRESETS
            .iter()
            .filter(|preset| preset.section == section)
            .filter(|preset| preset_matches(preset, &query, cx))
            .collect::<Vec<_>>();
        if entries.is_empty() {
            continue;
        }
        any = true;
        let open = !query.is_empty() || !this.create_collapsed.contains(&section);
        col = col.child(preset_group(
            this,
            view.clone(),
            section,
            &entries,
            open,
            cx,
        ));
    }
    if !any {
        col = col.child(
            div()
                .rounded_md()
                .border_1()
                .border_dashed()
                .border_color(cx.theme().border)
                .p_4()
                .text_center()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child(tr(cx, "banner-designer.create.preset-empty")),
        );
    }
    col
}

fn preset_group(
    this: &BannerDesigner,
    view: WeakEntity<BannerDesigner>,
    section: BannerPresetSection,
    entries: &[&'static BannerPreset],
    open: bool,
    cx: &App,
) -> Div {
    let toggle_view = view.clone();
    let toggle = div()
        .id(("banner-preset-section", section as usize))
        .flex()
        .items_center()
        .gap(px(6.))
        .cursor_pointer()
        .on_click(move |_, _, cx| toggle_preset_section(&toggle_view, section, cx))
        .child(
            Icon::new(if open {
                DesignIcon::ChevronDown
            } else {
                DesignIcon::ChevronRight
            })
            .size(px(16.))
            .text_color(cx.theme().muted_foreground),
        )
        .child(
            div()
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(cx.theme().muted_foreground)
                .child(tr(cx, super::super::names::preset_section_key(section))),
        )
        .child(
            div()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child(entries.len().to_string()),
        );
    let mut group = v_flex().gap_2().child(toggle);
    if open {
        let mut grid = div().grid().grid_cols(7).gap_2().w_full();
        for preset in entries {
            grid = grid.child(preset_tile(this, view.clone(), preset, cx));
        }
        group = group.child(grid);
    }
    group
}

impl BannerDesigner {
    fn flip_preset_section(&mut self, section: BannerPresetSection, cx: &mut Context<'_, Self>) {
        if let Some(index) = self
            .create_collapsed
            .iter()
            .position(|entry| *entry == section)
        {
            self.create_collapsed.remove(index);
        } else {
            self.create_collapsed.push(section);
        }
        cx.notify();
    }
}

fn toggle_preset_section(
    view: &WeakEntity<BannerDesigner>,
    section: BannerPresetSection,
    cx: &mut App,
) {
    if let Some(entity) = view.upgrade() {
        entity.update(cx, |this, cx| this.flip_preset_section(section, cx));
    }
}

fn preset_tile(
    this: &BannerDesigner,
    view: WeakEntity<BannerDesigner>,
    preset: &'static BannerPreset,
    cx: &App,
) -> AnyElement {
    let surfaces = SurfaceLevels::current(cx);
    let design = preset.design();
    let name = preset_name(preset, cx);
    let index = BANNER_PRESETS
        .iter()
        .position(|entry| entry.id == preset.id)
        .unwrap_or_default();
    div()
        .id(("banner-preset", index))
        .flex()
        .flex_col()
        .items_center()
        .gap_2()
        .p_2()
        .min_w_0()
        .rounded_md()
        .border_1()
        .border_color(surfaces.border)
        .bg(surfaces.raised)
        .cursor_pointer()
        .hover(move |style| style.border_color(surfaces.accent_text))
        .child(banner_preview(&this.images, &design, 2, cx))
        .child(
            div()
                .w_full()
                .text_center()
                .text_size(px(11.))
                .line_height(px(14.))
                .text_color(cx.theme().muted_foreground)
                .child(name),
        )
        .on_click(move |_, window, cx| choose_preset(&view, &design, window, cx))
        .into_any_element()
}

fn choose_preset(
    view: &WeakEntity<BannerDesigner>,
    design: &BannerDesign,
    window: &mut Window,
    cx: &mut App,
) {
    let design = design.clone();
    close_after(view, window, cx, move |this, cx| {
        this.open_design(design, cx);
    });
}

fn preset_name(preset: &BannerPreset, cx: &App) -> String {
    if let Some(label) = preset.label {
        return label.to_owned();
    }
    match super::super::names::preset_name_key(preset.id) {
        Some(key) => tr(cx, key).to_owned(),
        None => preset.id.to_owned(),
    }
}

fn preset_matches(preset: &BannerPreset, query: &str, cx: &App) -> bool {
    query.is_empty() || preset_name(preset, cx).to_lowercase().contains(query)
}
