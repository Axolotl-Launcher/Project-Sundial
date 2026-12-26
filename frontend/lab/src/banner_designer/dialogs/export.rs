// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Export dialog: give command, item data and design JSON in three game dialects.

use super::{cancel_button, dialog_closed};
use crate::banner_designer::widgets::{color_swatch, section};
use crate::banner_designer::{BannerDesigner, Dialog};
use crate::i18n::{tr, tr_args};
use axlauncher_core::desktop::banner_designer::{
    BannerCommandOptions, BannerDesign, BannerExportFormat, BannerGameVersion, DyeColor,
    describe_banner_materials, save_export, to_design_json, to_give_command, to_item_data,
    unsupported_patterns,
};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, AnyElement, App, ClipboardItem, Context, DesignIcon, DialogFooter, Disableable,
    Div, Icon, QuietTabs, ScrollableElement, SurfaceLevels, WeakEntity, Window, div, h_flex,
    open_quiet_dialog, px, secondary_button, square_icon_button, v_flex,
};
use std::{path::PathBuf, time::Duration};

const FORMATS: [BannerExportFormat; 3] = [
    BannerExportFormat::Give,
    BannerExportFormat::Data,
    BannerExportFormat::Json,
];
const VERSIONS: [BannerGameVersion; 3] = [
    BannerGameVersion::Modern,
    BannerGameVersion::ItemNbt,
    BannerGameVersion::Classic,
];

impl BannerDesigner {
    pub(crate) fn show_export(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        show_export_dialog(self, window, cx);
    }

    fn export_code(&self, design: &BannerDesign) -> String {
        match self.export_format {
            BannerExportFormat::Json => to_design_json(design),
            BannerExportFormat::Give => to_give_command(
                design,
                &BannerCommandOptions {
                    version: self.export_version,
                    ..BannerCommandOptions::default()
                },
            ),
            BannerExportFormat::Data => to_item_data(design, self.export_version),
        }
    }

    fn change_export_format(&mut self, index: usize, cx: &mut Context<'_, Self>) {
        let Some(format) = FORMATS.get(index).copied() else {
            return;
        };
        self.reset_export_feedback();
        let version = self.export_version;
        self.set_export(format, version, cx);
    }

    fn change_export_version(&mut self, index: usize, cx: &mut Context<'_, Self>) {
        let Some(version) = VERSIONS.get(index).copied() else {
            return;
        };
        self.reset_export_feedback();
        let format = self.export_format;
        self.set_export(format, version, cx);
    }

    fn reset_export_feedback(&mut self) {
        self.export_copied = false;
        self.export_saved = false;
        self.export_failed = false;
    }

    fn copy_export(&mut self, text: String, cx: &mut Context<'_, Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        self.export_copied = true;
        self.schedule_export_clear(cx);
        cx.notify();
    }

    fn finish_save(&mut self, result: Result<(), String>, cx: &mut Context<'_, Self>) {
        self.export_failed = result.is_err();
        self.export_saved = result.is_ok();
        if result.is_ok() {
            self.schedule_export_clear(cx);
        }
        cx.notify();
    }

    fn schedule_export_clear(&mut self, cx: &mut Context<'_, Self>) {
        self.export_timer += 1;
        let epoch = self.export_timer;
        cx.spawn(async move |view, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(1500))
                .await;
            let _ = view.update(cx, |this, cx| this.clear_export_flag(epoch, cx));
        })
        .detach();
    }

    fn clear_export_flag(&mut self, epoch: u64, cx: &mut Context<'_, Self>) {
        if self.export_timer == epoch {
            self.export_saved = false;
            self.export_copied = false;
            cx.notify();
        }
    }
}

fn show_export_dialog(
    this: &mut BannerDesigner,
    window: &mut Window,
    cx: &mut Context<'_, BannerDesigner>,
) {
    if this.design.is_none() {
        return;
    }
    this.dialog = Some(Dialog::Export);
    this.reset_export_feedback();
    this.export_timer += 1;
    let view = cx.entity().downgrade();
    let closed = view.clone();
    open_quiet_dialog(window, cx, move |dialog, _, cx| {
        let closed = closed.clone();
        let Some(entity) = view.upgrade() else {
            return dialog;
        };
        let this = entity.read(cx);
        let Some(design) = this.design.clone() else {
            return dialog;
        };
        let code = this.export_code(&design);
        let close = cancel_button(
            "banner-export-close",
            "banner-designer.export.close",
            view.clone(),
            cx,
        );
        let actions = h_flex()
            .w_full()
            .justify_between()
            .items_center()
            .gap_2()
            .child(save_button(this, &code, view.clone(), cx))
            .child(close);
        dialog
            .title(tr(cx, "banner-designer.export.title"))
            .w(px(800.))
            .child(export_body(this, &design, &code, view.clone(), cx))
            .footer(DialogFooter::new().child(actions))
            .on_close(move |_, _, cx| dialog_closed(&closed, cx))
    });
}

fn save_button(
    this: &BannerDesigner,
    code: &str,
    view: WeakEntity<BannerDesigner>,
    cx: &App,
) -> AnyElement {
    if this.export_format == BannerExportFormat::Json || code.is_empty() {
        return div().into_any_element();
    }
    let (key, icon) = if this.export_saved {
        ("banner-designer.export.saved", DesignIcon::Check)
    } else {
        ("banner-designer.export.save-file", DesignIcon::Save)
    };
    let format = this.export_format;
    let text = code.to_owned();
    let Some(root) = &this.root else {
        return div().into_any_element();
    };
    let start = root.workspace().to_path_buf();
    if !start.is_dir() {
        return div().into_any_element();
    }
    secondary_button("banner-export-save", false, cx)
        .icon(icon)
        .label(tr(cx, key))
        .on_click(move |_, window, cx| {
            choose_export_path(&view, start.clone(), format, text.clone(), window, cx)
        })
        .into_any_element()
}

fn choose_export_path(
    view: &WeakEntity<BannerDesigner>,
    start: PathBuf,
    format: BannerExportFormat,
    text: String,
    window: &mut Window,
    cx: &mut App,
) {
    let name = if format == BannerExportFormat::Json {
        "banner-design.json"
    } else {
        "banner-item-data.txt"
    };
    let prompt = cx.prompt_for_new_path(&start, Some(name));
    let view = view.clone();
    let task = window.spawn(cx, async move |cx| {
        let chosen = prompt.await.ok().and_then(Result::ok).flatten();
        let Some(path) = chosen else {
            return;
        };
        let result = cx
            .background_spawn(async move { save_export(&path, &text) })
            .await;
        let _ = view.update_in(cx, |this, _, cx| this.finish_save(result, cx));
    });
    task.detach();
}

fn change_format(view: &WeakEntity<BannerDesigner>, index: usize, cx: &mut App) {
    if let Some(entity) = view.upgrade() {
        entity.update(cx, |this, cx| this.change_export_format(index, cx));
    }
}

fn change_version(view: &WeakEntity<BannerDesigner>, index: usize, cx: &mut App) {
    if let Some(entity) = view.upgrade() {
        entity.update(cx, |this, cx| this.change_export_version(index, cx));
    }
}

fn copy_code(view: &WeakEntity<BannerDesigner>, text: String, cx: &mut App) {
    if let Some(entity) = view.upgrade() {
        entity.update(cx, |this, cx| this.copy_export(text, cx));
    }
}

fn export_body(
    this: &BannerDesigner,
    design: &BannerDesign,
    code: &str,
    view: WeakEntity<BannerDesigner>,
    cx: &App,
) -> Div {
    let format_index = FORMATS
        .iter()
        .position(|format| *format == this.export_format)
        .unwrap_or_default();
    let format_view = view.clone();
    let format_tabs = QuietTabs::segmented("banner-export-format")
        .tab(None, tr(cx, "banner-designer.export.give"))
        .tab(None, tr(cx, "banner-designer.export.data"))
        .tab(None, tr(cx, "banner-designer.export.json"))
        .selected_index(format_index)
        .on_change(move |index, _, cx| change_format(&format_view, *index, cx));
    let mut header = h_flex()
        .w_full()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap_3()
        .child(format_tabs);
    if this.export_format != BannerExportFormat::Json {
        header = header.child(version_picker(this, view.clone(), cx));
    }
    let mut body = v_flex()
        .gap_4()
        .child(header)
        .child(code_box(this, code, view, cx));
    if this.export_format != BannerExportFormat::Json {
        body = body
            .child(version_hint(this.export_version, cx))
            .child(missing_patterns_warning(design, this.export_version, cx));
    }
    if this.export_failed {
        body = body.child(
            div()
                .text_xs()
                .text_color(cx.theme().danger)
                .child(tr(cx, "banner-designer.export.save-failed")),
        );
    }
    body.child(materials_section(design, cx))
}

fn version_picker(this: &BannerDesigner, view: WeakEntity<BannerDesigner>, cx: &App) -> Div {
    let index = VERSIONS
        .iter()
        .position(|version| *version == this.export_version)
        .unwrap_or_default();
    let tabs = QuietTabs::segmented("banner-export-version")
        .tab(None, tr(cx, "banner-designer.export.version.modern"))
        .tab(None, tr(cx, "banner-designer.export.version.legacy"))
        .tab(None, tr(cx, "banner-designer.export.version.classic"))
        .selected_index(index)
        .on_change(move |index, _, cx| change_version(&view, *index, cx));
    h_flex()
        .gap_2()
        .items_center()
        .child(
            div()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child(tr(cx, "banner-designer.export.version")),
        )
        .child(tabs)
}

fn version_hint(version: BannerGameVersion, cx: &App) -> Div {
    let key = match version {
        BannerGameVersion::Modern => "banner-designer.export.hint.modern",
        BannerGameVersion::ItemNbt => "banner-designer.export.hint.legacy",
        BannerGameVersion::Classic => "banner-designer.export.hint.classic",
    };
    div()
        .text_xs()
        .text_color(cx.theme().muted_foreground)
        .child(tr(cx, key))
}

fn missing_patterns_warning(design: &BannerDesign, version: BannerGameVersion, cx: &App) -> Div {
    let missing = unsupported_patterns(design, version);
    if missing.is_empty() {
        return div();
    }
    let names = pattern_names(&missing, cx);
    let warning = cx.theme().warning;
    h_flex()
        .items_start()
        .gap_2()
        .text_xs()
        .text_color(warning)
        .child(
            Icon::new(DesignIcon::TriangleAlert)
                .size(px(14.))
                .flex_shrink_0()
                .text_color(warning),
        )
        .child(div().child(tr_args(
            cx,
            "banner-designer.export.dropped",
            &[("patterns", &names)],
        )))
}

fn pattern_names(
    missing: &[axlauncher_core::desktop::banner_designer::BannerPattern],
    cx: &App,
) -> String {
    let mut names = String::new();
    for pattern in missing {
        if !names.is_empty() {
            names.push_str(", ");
        }
        names.push_str(tr(cx, super::super::names::pattern_key(*pattern)));
    }
    names
}

fn code_box(this: &BannerDesigner, code: &str, view: WeakEntity<BannerDesigner>, cx: &App) -> Div {
    let surfaces = SurfaceLevels::current(cx);
    let text = code.to_owned();
    let (copy_key, copy_icon) = if this.export_copied {
        ("banner-designer.export.copied", DesignIcon::Check)
    } else {
        ("banner-designer.export.copy", DesignIcon::Copy)
    };
    let copy = square_icon_button("banner-export-copy", copy_icon, tr(cx, copy_key), false, cx)
        .disabled(code.is_empty())
        .on_click(move |_, _, cx| copy_code(&view, text.clone(), cx));
    let content = if code.is_empty() {
        div()
            .text_xs()
            .text_color(cx.theme().muted_foreground)
            .child(tr(cx, "banner-designer.export.no-item-data"))
            .into_any_element()
    } else {
        div()
            .id("banner-export-code")
            .max_h(px(224.))
            .overflow_y_scrollbar()
            .font_family(cx.theme().mono_font_family.clone())
            .text_xs()
            .line_height(px(18.))
            .child(code.to_owned())
            .into_any_element()
    };
    div()
        .relative()
        .w_full()
        .rounded_md()
        .border_1()
        .border_color(surfaces.border)
        .bg(surfaces.raised)
        .p_3()
        .pr(px(48.))
        .child(content)
        .child(div().absolute().top(px(8.)).right(px(8.)).child(copy))
}

fn materials_section(design: &BannerDesign, cx: &App) -> Div {
    let materials = describe_banner_materials(design);
    let color_name = tr(cx, super::super::names::color_key(design.base_color));
    let banner_name = tr_args(
        cx,
        "banner-designer.export.banner-item",
        &[("color", color_name)],
    );
    let mut list = v_flex().gap(px(6.)).child(material_row(
        Some((design.base_color, 20.)),
        banner_name,
        1,
        cx,
    ));
    for dye in &materials.dyes {
        let color = tr(cx, super::super::names::color_key(dye.color));
        let name = tr_args(cx, "banner-designer.export.dye-item", &[("color", color)]);
        list = list.child(material_row(Some((dye.color, 20.)), name, dye.count, cx));
    }
    let mut body = v_flex()
        .gap_2()
        .child(section("banner-designer.export.materials", cx))
        .child(list);
    if materials.dyes.is_empty() {
        body = body.child(
            div()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child(tr(cx, "banner-designer.export.no-dyes")),
        );
    }
    if !materials.pattern_items.is_empty() {
        body = body.child(pattern_items(&materials.pattern_items, cx));
    }
    body
}

fn pattern_items(items: &[String], cx: &App) -> Div {
    let mut list = v_flex().gap(px(6.));
    for item in items {
        let name = super::super::names::pattern_item_key(item)
            .map(|key| tr(cx, key).to_owned())
            .unwrap_or_else(|| item.clone());
        list = list.child(material_row(None, name, 1, cx));
    }
    v_flex()
        .gap_2()
        .child(section("banner-designer.export.pattern-items", cx).pt_2())
        .child(list)
        .child(
            div()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child(tr(cx, "banner-designer.export.pattern-item-note")),
        )
}

fn material_row(swatch: Option<(DyeColor, f32)>, name: String, count: usize, cx: &App) -> Div {
    let icon = match swatch {
        Some((color, size)) => color_swatch(color, size, cx).into_any_element(),
        None => div()
            .flex()
            .items_center()
            .justify_center()
            .size(px(20.))
            .flex_shrink_0()
            .rounded(px(4.))
            .bg(cx.theme().secondary)
            .child(
                Icon::new(DesignIcon::Layers)
                    .size(px(13.))
                    .text_color(cx.theme().muted_foreground),
            )
            .into_any_element(),
    };
    h_flex()
        .items_center()
        .gap_2()
        .text_sm()
        .child(icon)
        .child(div().min_w_0().flex_1().truncate().child(name))
        .child(
            div()
                .flex_shrink_0()
                .text_color(cx.theme().muted_foreground)
                .child(format!("× {count}")),
        )
}
