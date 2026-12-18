// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use axlauncher_ui::{
    ActiveTheme, AnyElement, DesignIcon, Div, FontWeight, Icon, IconName, QuietSwitch, QuietTabs,
    ScrollableElement, SurfaceLevels, div, h_flex, motion, prelude::*, secondary_button,
    square_icon_button, v_flex,
};
impl Workshop {
    pub(super) fn inspector(&self, doc: &Doc, cx: &Context<'_, Self>) -> AnyElement {
        let tabs = self.inspector_heading(cx);
        let content = match self.panel {
            Panel::Info => self.info(doc, cx),
            Panel::Export => self.exports(cx),
            Panel::Files => self.files(cx),
            Panel::Materials | Panel::Replace => self.catalog(doc, cx),
            _ => self.edit_panel(doc, cx),
        };
        let levels = SurfaceLevels::current(cx);
        let scroll = v_flex()
            .id(("workshop-panel", self.panel as usize))
            .size_full()
            .overflow_y_scrollbar()
            .child(content);
        v_flex()
            .debug_selector(|| "workshop-inspector".into())
            .size_full()
            .rounded_xl()
            .border_1()
            .border_color(levels.border)
            .p_3()
            .gap_3()
            .bg(levels.card)
            .text_sm()
            .overflow_hidden()
            .child(tabs)
            .child(motion::slide_pane(
                div().min_h_0().flex_1().child(scroll),
                "workshop-pane",
                self.panel as usize,
            ))
            .into_any_element()
    }
    fn inspector_heading(&self, cx: &Context<'_, Self>) -> Div {
        let header = h_flex().flex_shrink_0().gap_2();
        let title = match self.panel {
            Panel::Replace => Some("workshop.replace"),
            Panel::Files => Some("workshop.instances"),
            Panel::Export => Some("workshop.export"),
            _ => None,
        };
        if let Some(key) = title {
            return header
                .child(
                    square_icon_button(
                        "panel-back",
                        IconName::ArrowLeft,
                        tr(cx, "workshop.edit"),
                        false,
                        cx,
                    )
                    .on_click(cx.listener(|this, _, window, cx| this.tab(Panel::Edit, window, cx))),
                )
                .child(div().font_weight(FontWeight::SEMIBOLD).child(tr(cx, key)));
        }
        let panels = [Panel::Edit, Panel::Materials, Panel::Info];
        header.child(
            QuietTabs::segmented("workshop-inspector-tabs")
                .tab(Some(Icon::new(DesignIcon::Pencil)), tr(cx, "workshop.edit"))
                .tab(
                    Some(Icon::new(DesignIcon::Boxes)),
                    tr(cx, "workshop.materials"),
                )
                .tab(Some(Icon::new(IconName::Info)), tr(cx, "workshop.info"))
                .selected_index(
                    panels
                        .iter()
                        .position(|p| *p == self.panel)
                        .unwrap_or_default(),
                )
                .on_change(
                    cx.listener(move |this, i: &usize, window, cx| {
                        this.tab(panels[*i], window, cx)
                    }),
                ),
        )
    }
    fn edit_panel(&self, doc: &Doc, cx: &Context<'_, Self>) -> Div {
        let e = &self.editor;
        let mut col = v_flex().gap_3();
        if let Some(&block) = e.selection.iter().min() {
            col = col.child(self.selection_details(doc, block, cx));
        }
        if e.filter.only.is_some() || !e.filter.hidden.is_empty() {
            col = col.child(
                action("workshop.show", false, cx)
                    .on_click(cx.listener(|this, _, _, cx| this.show_all(cx))),
            );
        }
        col.child(self.transforms(cx))
            .child(self.regions(doc, cx))
            .child(self.display_options(cx))
    }
    fn transforms(&self, cx: &Context<'_, Self>) -> Div {
        let mut group = section("workshop.transform", cx);
        for pair in [
            [
                ("workshop.ccw", Transform::RotateCounterClockwise),
                ("workshop.cw", Transform::RotateClockwise),
            ],
            [
                ("workshop.mx", Transform::MirrorX),
                ("workshop.mz", Transform::MirrorZ),
            ],
        ] {
            group = group.child(
                h_flex()
                    .gap_2()
                    .child(Self::transform_button(pair[0], cx))
                    .child(Self::transform_button(pair[1], cx)),
            );
        }
        group
    }
    fn transform_button((key, op): (&'static str, Transform), cx: &Context<'_, Self>) -> Button {
        action(key, false, cx)
            .flex_1()
            .min_w_0()
            .on_click(cx.listener(move |this, _, _, cx| this.transform(op, cx)))
    }
    fn display_options(&self, cx: &Context<'_, Self>) -> Div {
        let filter = &self.editor.filter;
        let mut group = section("workshop.view", cx);
        for (key, active) in [
            ("workshop.glass", filter.seamless),
            ("workshop.bounds", filter.bounds),
            ("workshop.translucent", filter.translucent),
        ] {
            group = group.child(
                h_flex().h_8().justify_between().child(tr(cx, key)).child(
                    QuietSwitch::new(key, tr(cx, key), active)
                        .hide_label()
                        .on_change(cx.listener(move |this, _, _, cx| this.toggle(key, cx))),
                ),
            );
        }
        group
    }
    fn exports(&self, cx: &Context<'_, Self>) -> Div {
        let mut col = v_flex().gap_2();
        for (ext, key, icon) in [
            ("litematic", "Litematica", DesignIcon::FileBox),
            ("schem", "Sponge v3", DesignIcon::FileBox),
            ("png", tr(cx, "workshop.png"), DesignIcon::Image),
            ("csv", tr(cx, "workshop.materials"), DesignIcon::ListChecks),
            ("json", tr(cx, "workshop.materials"), DesignIcon::ListChecks),
        ] {
            col = col.child(
                secondary_button(ext, ext == "png" && self.stage.pixels.is_none(), cx)
                    .icon(icon)
                    .label(format!("{key}  ·  .{ext}"))
                    .on_click(cx.listener(move |this, _, _, cx| this.export(ext, cx))),
            );
        }
        col
    }
    fn info(&self, doc: &Doc, cx: &Context<'_, Self>) -> Div {
        let m = doc.metadata();
        let mut col = v_flex()
            .gap_2()
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(m.name.unwrap_or(m.file).to_owned()),
            )
            .child(format!("{} · v{}", m.format, m.format_version))
            .child(
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(format!("{:?} → {:?}", doc.min(), doc.max())),
            );
        if let Some(d) = &m.description {
            col = col.child((*d).to_owned());
        }
        for (key, value) in [
            ("workshop.author", m.author.map(str::to_owned)),
            ("workshop.created", m.created_at.and_then(display_time)),
            ("workshop.modified", m.modified_at.and_then(display_time)),
            ("workshop.version", m.data_version.map(|v| v.to_string())),
            ("workshop.blocks", Some(m.block_count.to_string())),
            ("workshop.entities", Some(m.entity_count.to_string())),
            ("workshop.tiles", Some(m.block_entity_count.to_string())),
        ]
        .into_iter()
        .filter_map(|(key, v)| Some((key, v?)))
        {
            col = col.child(
                h_flex()
                    .justify_between()
                    .gap_2()
                    .child(
                        div()
                            .text_color(cx.theme().muted_foreground)
                            .child(tr(cx, key)),
                    )
                    .child(div().min_w_0().truncate().child(value)),
            );
        }
        col.child(div().text_xs().child(m.source_path.to_owned()))
            .child(
                action("workshop.reload", false, cx).on_click(
                    cx.listener(|this, _, _, cx| this.load(this.editor.path.clone(), cx)),
                ),
            )
    }
    fn regions(&self, doc: &Doc, cx: &Context<'_, Self>) -> Div {
        let mut col = section("workshop.regions", cx);
        for (i, r) in doc.regions().iter().enumerate() {
            col = col.child(Self::region_row(
                i,
                r,
                !self.editor.filter.regions.contains(&i),
                cx,
            ));
        }
        col
    }
    fn focus_region(&mut self, i: usize, cx: &mut Context<'_, Self>) {
        let e = &mut self.editor;
        let Some(doc) = &e.doc else { return };
        let r = &doc.regions()[i];
        e.filter.regions.remove(&i);
        let lo = e.filter.offset(doc, r.min);
        let hi = camera::add(e.filter.offset(doc, r.max), [1.; 3]);
        let d = camera::sub(hi, lo);
        e.camera.center = camera::mul(camera::add(lo, hi), 0.5);
        e.camera.distance = camera::dot(d, d).sqrt() * 1.4;
        self.rebuild(cx);
    }
}

impl Workshop {
    fn show_all(&mut self, cx: &mut Context<'_, Self>) {
        self.editor.filter.hidden = Arc::default();
        self.editor.filter.only = None;
        self.rebuild(cx);
    }
}
impl Workshop {
    fn region_row(
        i: usize,
        r: &axlauncher_core::desktop::schematic::PreviewRegion,
        shown: bool,
        cx: &Context<'_, Self>,
    ) -> Div {
        let (eye, key) = if shown {
            (IconName::Eye, "workshop.hide")
        } else {
            (IconName::EyeOff, "workshop.show")
        };
        h_flex()
            .gap_1()
            .child(
                v_flex()
                    .min_w_0()
                    .flex_1()
                    .child(div().truncate().child(r.name.clone()))
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child(format!("{} · {}", tr(cx, "workshop.blocks"), r.block_count)),
                    ),
            )
            .child(
                square_icon_button(("region", i), eye, tr(cx, key), false, cx)
                    .on_click(cx.listener(move |this, _, _, cx| this.toggle_region(i, cx))),
            )
            .child(
                square_icon_button(
                    ("focus-region", i),
                    DesignIcon::ScanSearch,
                    tr(cx, "workshop.focus"),
                    false,
                    cx,
                )
                .on_click(cx.listener(move |this, _, _, cx| this.focus_region(i, cx))),
            )
    }
}
fn display_time(ms: i64) -> Option<String> {
    let timestamp = jiff::Timestamp::from_millisecond(ms).ok()?;
    Some(
        timestamp
            .to_zoned_datetime(jiff::tz::TimeZone::system())
            .strftime("%Y-%m-%d %H:%M")
            .to_string(),
    )
}

impl Workshop {
    fn toggle_region(&mut self, i: usize, cx: &mut Context<'_, Self>) {
        let set = &mut self.editor.filter.regions;
        if !set.remove(&i) {
            set.insert(i);
        }
        self.rebuild(cx);
    }
}

fn section(key: &'static str, cx: &axlauncher_ui::App) -> Div {
    v_flex().pt_2().gap_2().child(
        div()
            .text_xs()
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(cx.theme().muted_foreground)
            .child(tr(cx, key)),
    )
}
