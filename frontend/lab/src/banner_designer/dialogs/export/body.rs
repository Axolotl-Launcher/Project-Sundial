// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Export dialog body: format tabs, dialect picker, code box and material list.

use super::{FORMATS, VERSIONS};
use crate::banner_designer::BannerDesigner;
use crate::banner_designer::icons::item_icon;
use crate::banner_designer::widgets::{color_swatch, section};
use crate::i18n::{tr, tr_args};
use axlauncher_core::desktop::banner_designer::{
    BannerDesign, BannerExportFormat, BannerGameVersion, DyeColor, describe_banner_materials,
    unsupported_patterns,
};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, AnyElement, App, DesignIcon, Disableable, Div, Entity, Icon, QuietTabs,
    ScrollableElement, SurfaceLevels, WeakEntity, div, h_flex, px, square_icon_button, v_flex,
};

impl BannerDesigner {
    pub(crate) fn export_body(
        this: &Self,
        design: &BannerDesign,
        code: &str,
        view: WeakEntity<Self>,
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
            .on_change(move |index, _, cx| BannerDesigner::change_format(&format_view, *index, cx));
        let mut header = h_flex()
            .w_full()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_3()
            .child(format_tabs);
        if this.export_format != BannerExportFormat::Json {
            header = header.child(BannerDesigner::version_picker(this, view.clone(), cx));
        }
        let mut body = v_flex()
            .gap_4()
            .child(header)
            .child(BannerDesigner::code_box(this, code, view, cx));
        if this.export_format != BannerExportFormat::Json {
            body = body
                .child(BannerDesigner::version_hint(this.export_version, cx))
                .child(BannerDesigner::missing_patterns_warning(
                    design,
                    this.export_version,
                    cx,
                ));
        }
        if this.export_failed {
            body = body.child(
                div()
                    .text_xs()
                    .text_color(cx.theme().danger)
                    .child(tr(cx, "banner-designer.export.save-failed")),
            );
        }
        body.child(BannerDesigner::materials_section(design, &this.items, cx))
    }
}

impl BannerDesigner {
    fn version_picker(this: &Self, view: WeakEntity<Self>, cx: &App) -> Div {
        let index = VERSIONS
            .iter()
            .position(|version| *version == this.export_version)
            .unwrap_or_default();
        let tabs = QuietTabs::segmented("banner-export-version")
            .tab(None, tr(cx, "banner-designer.export.version.modern"))
            .tab(None, tr(cx, "banner-designer.export.version.legacy"))
            .tab(None, tr(cx, "banner-designer.export.version.classic"))
            .selected_index(index)
            .on_change(move |index, _, cx| BannerDesigner::change_version(&view, *index, cx));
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
}

impl BannerDesigner {
    pub(crate) fn version_hint(version: BannerGameVersion, cx: &App) -> Div {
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
}

impl BannerDesigner {
    pub(crate) fn missing_patterns_warning(
        design: &BannerDesign,
        version: BannerGameVersion,
        cx: &App,
    ) -> Div {
        let missing = unsupported_patterns(design, version);
        if missing.is_empty() {
            return div();
        }
        let names = BannerDesigner::pattern_names(&missing, cx);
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
}

fn join_comma(items: Vec<&str>) -> String {
    let mut text = String::new();
    for item in items {
        if !text.is_empty() {
            text.push_str(", ");
        }
        text.push_str(item);
    }
    text
}

impl BannerDesigner {
    pub(crate) fn pattern_names(
        missing: &[axlauncher_core::desktop::banner_designer::BannerPattern],
        cx: &App,
    ) -> String {
        let names = missing
            .iter()
            .map(|pattern| tr(cx, crate::banner_designer::names::pattern_key(*pattern)))
            .collect();
        join_comma(names)
    }
}

impl BannerDesigner {
    fn code_box(this: &Self, code: &str, view: WeakEntity<Self>, cx: &App) -> Div {
        let surfaces = SurfaceLevels::current(cx);
        let text = code.to_owned();
        let (copy_key, copy_icon) = if this.export_copied {
            ("banner-designer.export.copied", DesignIcon::Check)
        } else {
            ("banner-designer.export.copy", DesignIcon::Copy)
        };
        let copy = square_icon_button("banner-export-copy", copy_icon, tr(cx, copy_key), false, cx)
            .disabled(code.is_empty())
            .on_click(move |_, _, cx| BannerDesigner::copy_code(&view, text.clone(), cx));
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
}

impl BannerDesigner {
    pub(super) fn materials_section(
        design: &BannerDesign,
        items: &Entity<crate::banner_designer::icons::ItemIcons>,
        cx: &App,
    ) -> Div {
        let materials = describe_banner_materials(design);
        let color_name = tr(
            cx,
            crate::banner_designer::names::color_key(design.base_color),
        );
        let banner_name = tr_args(
            cx,
            "banner-designer.export.banner-item",
            &[("color", color_name)],
        );
        let mut list = v_flex().gap(px(6.)).child(BannerDesigner::material_row(
            Some((design.base_color, 20.)),
            Some(&materials.banner_item),
            banner_name,
            1,
            items,
            cx,
        ));
        for dye in &materials.dyes {
            let color = tr(cx, crate::banner_designer::names::color_key(dye.color));
            let name = tr_args(cx, "banner-designer.export.dye-item", &[("color", color)]);
            list = list.child(BannerDesigner::material_row(
                Some((dye.color, 20.)),
                Some(&dye.item),
                name,
                dye.count,
                items,
                cx,
            ));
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
            body = body.child(BannerDesigner::pattern_items(
                &materials.pattern_items,
                items,
                cx,
            ));
        }
        body
    }
}

impl BannerDesigner {
    pub(super) fn pattern_items(
        patterns: &[String],
        items: &Entity<crate::banner_designer::icons::ItemIcons>,
        cx: &App,
    ) -> Div {
        let mut list = v_flex().gap(px(6.));
        for item in patterns {
            let name = crate::banner_designer::names::pattern_item_key(item)
                .map(|key| tr(cx, key).to_owned())
                .unwrap_or_else(|| item.clone());
            list = list.child(BannerDesigner::material_row(
                None,
                Some(item),
                name,
                1,
                items,
                cx,
            ));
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
}

impl BannerDesigner {
    pub(super) fn material_row(
        swatch: Option<(DyeColor, f32)>,
        item_id: Option<&str>,
        name: String,
        count: usize,
        items: &Entity<crate::banner_designer::icons::ItemIcons>,
        cx: &App,
    ) -> Div {
        let icon = if let Some(id) = item_id.filter(|id| items.read(cx).icon(id).is_some()) {
            item_icon(items, id, 20., cx)
        } else {
            Self::material_fallback_icon(swatch, cx)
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

    fn material_fallback_icon(swatch: Option<(DyeColor, f32)>, cx: &App) -> AnyElement {
        match swatch {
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
        }
    }
}
