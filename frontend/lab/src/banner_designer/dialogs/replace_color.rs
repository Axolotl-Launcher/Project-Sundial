// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Replace colors dialog: pick colors in use, then the dye they become.

use super::{cancel_button, close_after, dialog_closed};
use crate::banner_designer::widgets::{color_grid, color_swatch, framed_preview, section};
use crate::banner_designer::{BannerDesigner, Dialog};
use crate::i18n::tr;
use axlauncher_core::desktop::banner_designer::{
    BannerColorReplaceOptions, BannerColorUsage, BannerDesign, DyeColor, describe_color_usage,
    replace_banner_colors,
};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, AnyElement, App, Context, DesignIcon, DialogFooter, Div, FontWeight, Icon,
    QuietDialog, QuietSwitch, SurfaceLevels, WeakEntity, Window, div, h_flex, library,
    open_quiet_dialog, primary_button, px, v_flex,
};

impl BannerDesigner {
    pub(crate) fn show_replace_colors(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        show_replace_colors_dialog(self, window, cx);
    }

    fn toggle_replace_color(&mut self, color: DyeColor, cx: &mut Context<'_, Self>) {
        let Some(index) = self
            .replace_selected
            .iter()
            .position(|entry| *entry == color)
        else {
            self.add_replace_color(color);
            cx.notify();
            return;
        };
        self.replace_selected.remove(index);
        cx.notify();
    }

    fn add_replace_color(&mut self, color: DyeColor) {
        self.replace_selected.push(color);
        if self
            .design
            .as_ref()
            .is_some_and(|design| design.base_color == color)
        {
            self.replace_include_base = true;
        }
    }

    fn toggle_replace_all(&mut self, cx: &mut Context<'_, Self>) {
        let usage = self.design.as_ref().map(usage_rows).unwrap_or_default();
        let all = !usage.is_empty()
            && usage
                .iter()
                .all(|row| self.replace_selected.contains(&row.color));
        self.replace_selected = if all {
            Vec::new()
        } else {
            usage.into_iter().map(|row| row.color).collect()
        };
        if !all {
            self.replace_include_base = true;
        }
        cx.notify();
    }

    fn set_replace_target(&mut self, color: DyeColor, cx: &mut Context<'_, Self>) {
        self.replace_target = color;
        cx.notify();
    }

    fn set_replace_include_base(&mut self, include: bool, cx: &mut Context<'_, Self>) {
        self.replace_include_base = include;
        cx.notify();
    }

    fn apply_replace(&mut self, cx: &mut Context<'_, Self>) {
        let options = BannerColorReplaceOptions {
            colors: self.replace_selected.clone(),
            target: self.replace_target,
            include_base: Some(self.replace_include_base),
        };
        self.replace_colors(options, cx);
    }
}

fn usage_rows(design: &BannerDesign) -> Vec<BannerColorUsage> {
    describe_color_usage(design)
        .into_iter()
        .filter(|usage| usage.layers > 0)
        .collect()
}

fn show_replace_colors_dialog(
    this: &mut BannerDesigner,
    window: &mut Window,
    cx: &mut Context<'_, BannerDesigner>,
) {
    let Some(design) = this.design.clone() else {
        return;
    };
    this.dialog = Some(Dialog::ReplaceColors);
    let usage = usage_rows(&design);
    this.replace_selected = usage.iter().map(|row| row.color).collect();
    this.replace_target = DyeColor::ALL
        .into_iter()
        .find(|color| usage.iter().all(|row| row.color != *color))
        .unwrap_or(DyeColor::White);
    this.replace_include_base = true;
    let view = cx.entity().downgrade();
    open_quiet_dialog(window, cx, move |dialog, _, cx| {
        build_replace_dialog(dialog, &view, cx)
    });
}

fn build_replace_dialog(
    dialog: QuietDialog,
    view: &WeakEntity<BannerDesigner>,
    cx: &mut App,
) -> QuietDialog {
    let Some(entity) = view.upgrade() else {
        return dialog;
    };
    let this = entity.read(cx);
    let Some(design) = this.design.clone() else {
        return dialog;
    };
    let usage = usage_rows(&design);
    let all_selected = !usage.is_empty()
        && usage
            .iter()
            .all(|row| this.replace_selected.contains(&row.color));
    let can_apply = !this.replace_selected.is_empty()
        && this
            .replace_selected
            .iter()
            .any(|color| *color != this.replace_target);
    let toggle = library::button("banner-replace-toggle", library::Tone::Plain, cx)
        .compact()
        .label(tr(
            cx,
            if all_selected {
                "banner-designer.replace-color.clear"
            } else {
                "banner-designer.replace-color.select-all"
            },
        ))
        .on_click({
            let view = view.clone();
            move |_, _, cx| toggle_all_replace(&view, cx)
        });
    let cancel = cancel_button(
        "banner-replace-cancel",
        "banner-designer.replace-color.cancel",
        view.clone(),
        cx,
    );
    let confirm = primary_button("banner-replace-confirm", !can_apply, cx)
        .label(tr(cx, "banner-designer.replace-color.confirm"))
        .on_click({
            let view = view.clone();
            move |_, window, cx| confirm_replace(&view, window, cx)
        });
    let closed = view.clone();
    dialog
        .title(tr(cx, "banner-designer.replace-color.title"))
        .w(px(576.))
        .child(replace_body(this, &design, usage, toggle, view.clone(), cx))
        .footer(DialogFooter::new().child(cancel).child(confirm))
        .on_close(move |_, _, cx| dialog_closed(&closed, cx))
}

fn toggle_all_replace(view: &WeakEntity<BannerDesigner>, cx: &mut App) {
    if let Some(entity) = view.upgrade() {
        entity.update(cx, |this, cx| this.toggle_replace_all(cx));
    }
}

fn confirm_replace(view: &WeakEntity<BannerDesigner>, window: &mut Window, cx: &mut App) {
    close_after(view, window, cx, |this, cx| this.apply_replace(cx));
}

fn replace_body(
    this: &BannerDesigner,
    design: &BannerDesign,
    usage: Vec<BannerColorUsage>,
    toggle: axlauncher_ui::Button,
    view: WeakEntity<BannerDesigner>,
    cx: &App,
) -> Div {
    let surfaces = SurfaceLevels::current(cx);
    let mut body = v_flex()
        .gap_4()
        .child(
            div()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child(tr(cx, "banner-designer.replace-color.description")),
        )
        .child(
            v_flex()
                .gap_2()
                .child(
                    h_flex()
                        .w_full()
                        .justify_between()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(cx.theme().muted_foreground)
                                .child(tr(cx, "banner-designer.replace-color.colors-in-use")),
                        )
                        .when(usage.len() > 1, |row| row.child(toggle)),
                )
                .child(usage_rows_view(this, design, &usage, view.clone(), cx)),
        );
    if this.replace_selected.contains(&design.base_color) {
        body = body.child(include_base_row(this, view.clone(), cx));
    }
    if !usage.is_empty() {
        body = body.child(replace_target_section(this, design, view, cx));
    }
    let _ = surfaces;
    body
}

fn include_base_row(this: &BannerDesigner, view: WeakEntity<BannerDesigner>, cx: &App) -> Div {
    let surfaces = SurfaceLevels::current(cx);
    let label = tr(cx, "banner-designer.replace-color.include-base");
    let switch = QuietSwitch::new("banner-replace-base", label, this.replace_include_base)
        .hide_label()
        .on_change(move |next, _, cx| set_include_base(&view, *next, cx));
    h_flex()
        .w_full()
        .justify_between()
        .items_center()
        .gap_3()
        .px_3()
        .py_2()
        .rounded_md()
        .border_1()
        .border_color(surfaces.border)
        .bg(surfaces.raised)
        .child(div().text_sm().child(label))
        .child(switch)
}

fn set_include_base(view: &WeakEntity<BannerDesigner>, include: bool, cx: &mut App) {
    if let Some(entity) = view.upgrade() {
        entity.update(cx, |this, cx| this.set_replace_include_base(include, cx));
    }
}

fn replace_target_section(
    this: &BannerDesigner,
    design: &BannerDesign,
    view: WeakEntity<BannerDesigner>,
    cx: &App,
) -> Div {
    let options = BannerColorReplaceOptions {
        colors: this.replace_selected.clone(),
        target: this.replace_target,
        include_base: Some(this.replace_include_base),
    };
    let preview = replace_banner_colors(design, &options).unwrap_or_else(|| design.clone());
    section("banner-designer.replace-color.replace-with", cx).child(
        h_flex()
            .items_start()
            .gap_3()
            .child(div().flex_1().min_w_0().child(color_grid(
                "banner-replace-target",
                this.replace_target,
                move |color, _, cx| pick_replace_target(&view, color, cx),
                cx,
            )))
            .child(framed_preview(&this.images, &preview, 4, cx)),
    )
}

fn pick_replace_target(view: &WeakEntity<BannerDesigner>, color: DyeColor, cx: &mut App) {
    if let Some(entity) = view.upgrade() {
        entity.update(cx, |this, cx| this.set_replace_target(color, cx));
    }
}

fn usage_rows_view(
    this: &BannerDesigner,
    design: &BannerDesign,
    usage: &[BannerColorUsage],
    view: WeakEntity<BannerDesigner>,
    cx: &App,
) -> Div {
    let surfaces = SurfaceLevels::current(cx);
    if usage.is_empty() {
        return div()
            .rounded_md()
            .border_1()
            .border_dashed()
            .border_color(surfaces.border)
            .p_4()
            .text_center()
            .text_xs()
            .text_color(cx.theme().muted_foreground)
            .child(tr(cx, "banner-designer.replace-color.empty"));
    }
    let mut list = v_flex().gap(px(6.));
    for row in usage {
        list = list.child(usage_row(this, design, *row, view.clone(), cx));
    }
    list
}

fn usage_checkbox(selected: bool, cx: &App) -> Div {
    let surfaces = SurfaceLevels::current(cx);
    div()
        .flex()
        .items_center()
        .justify_center()
        .size(px(16.))
        .flex_shrink_0()
        .rounded(px(4.))
        .border_1()
        .border_color(if selected {
            cx.theme().primary
        } else {
            cx.theme().foreground.opacity(0.25)
        })
        .bg(if selected {
            cx.theme().primary
        } else {
            surfaces.raised
        })
        .when(selected, |box_| {
            box_.child(
                Icon::new(DesignIcon::Check)
                    .size(px(12.))
                    .text_color(cx.theme().primary_foreground),
            )
        })
}

fn usage_trailing(row: BannerColorUsage, cx: &App) -> String {
    let mut trailing = BannerDesigner::layer_count_label(row.layers, cx);
    if row.base {
        trailing.push_str(" · ");
        trailing.push_str(tr(cx, "banner-designer.replace-color.base-tag"));
    }
    trailing
}

fn usage_row(
    this: &BannerDesigner,
    design: &BannerDesign,
    row: BannerColorUsage,
    view: WeakEntity<BannerDesigner>,
    cx: &App,
) -> AnyElement {
    let surfaces = SurfaceLevels::current(cx);
    let selected = this.replace_selected.contains(&row.color);
    let _ = design;
    h_flex()
        .id(("banner-replace-color", row.color as usize))
        .items_center()
        .gap_2()
        .px_3()
        .py_2()
        .rounded_md()
        .border_1()
        .border_color(if selected {
            cx.theme().primary
        } else {
            surfaces.border
        })
        .bg(surfaces.raised)
        .cursor_pointer()
        .hover(move |style| style.bg(surfaces.overlay))
        .on_click(move |_, _, cx| pick_replace_color(&view, row.color, cx))
        .child(usage_checkbox(selected, cx))
        .child(color_swatch(row.color, 20., cx))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_sm()
                .child(tr(cx, super::super::names::color_key(row.color))),
        )
        .child(
            div()
                .flex_shrink_0()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child(usage_trailing(row, cx)),
        )
        .into_any_element()
}

fn pick_replace_color(view: &WeakEntity<BannerDesigner>, color: DyeColor, cx: &mut App) {
    if let Some(entity) = view.upgrade() {
        entity.update(cx, |this, cx| this.toggle_replace_color(color, cx));
    }
}
