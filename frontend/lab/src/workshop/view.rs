// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use axlauncher_ui::{
    ActiveTheme, DesignIcon, Div, ExternalPaths, FontWeight, Icon, IconName, PageLayout, Render,
    Sizable, Slider, SurfaceLevels, div, h_flex, kit::component::spinner::Spinner, prelude::*, px,
    square_icon_button, v_flex,
};

impl Workshop {
    fn controls(&self, doc: &Doc, cx: &Context<'_, Self>) -> Div {
        let row = h_flex().flex_shrink_0().px_3().py_2().gap_3().text_sm();
        let e = &self.editor;
        if e.tool == Tool::Measure && !e.measure.is_empty() {
            return Self::measurement(row, e, cx);
        }
        let Some([layer, spacing]) = &self.sliders else {
            return row;
        };
        let (key, slider, value) = if e.tool == Tool::Spacing {
            (
                "workshop.spacing",
                spacing,
                format!("{}%", e.filter.spacing),
            )
        } else {
            (
                "workshop.level",
                layer,
                format!("{} / {}", e.filter.ceiling, doc.max()[1]),
            )
        };
        row.child(tr(cx, key))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(Slider::new(slider).accessibility_label(tr(cx, key))),
            )
            .child(value)
            .child(
                action("workshop.all", false, cx).on_click(cx.listener(|this, _, _, cx| {
                    this.all_layers(cx);
                })),
            )
    }
}
impl Render for Workshop {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        self.confirm_discard(window, cx);
        self.schedule(window, cx);
        let layout = PageLayout::new(window, cx);
        let mut page = v_flex()
            .id("workshop")
            .size_full()
            .min_h_0()
            .on_drop(cx.listener(|this, paths: &ExternalPaths, _, cx| {
                this.drop_paths(paths, cx);
            }))
            .child(layout.header(tr(cx, "workshop.title"), self.toolbar(cx), cx));
        if let Some(e) = self.error.clone() {
            page = page.child(Self::error_row(e, layout, cx));
        }
        if let Some(doc) = self.editor.doc.clone() {
            page = page.child(self.workspace(&doc, layout, window, cx));
        } else {
            page = page.child(self.start(layout, cx));
        }
        if self.busy.is_some() {
            page = page.child(
                h_flex()
                    .absolute()
                    .inset_0()
                    .occlude()
                    .justify_center()
                    .gap_3()
                    .bg(cx.theme().background.opacity(0.8))
                    .child(Spinner::new().with_size(px(18.)).color(cx.theme().primary))
                    .child(tr(cx, "workshop.loading"))
                    .child(
                        action("workshop.cancel", false, cx)
                            .on_click(cx.listener(|this, _, _, cx| this.cancel(cx))),
                    ),
            );
        }
        page
    }
}

impl Workshop {
    fn all_layers(&mut self, cx: &mut Context<'_, Self>) {
        if let Some(doc) = &self.editor.doc {
            self.editor.filter.ceiling = doc.max()[1];
            self.editor.filter.spacing = 0;
            self.slides(cx);
            self.rebuild(cx);
        }
    }
    fn drop_paths(&mut self, paths: &ExternalPaths, cx: &mut Context<'_, Self>) {
        if let Some(path) = paths.paths().first() {
            self.load(path.clone(), cx);
        }
    }
    fn workspace(
        &self,
        doc: &Doc,
        layout: PageLayout,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Div {
        let levels = SurfaceLevels::current(cx);
        let walk = self.editor.camera.walk;
        let canvas = v_flex()
            .relative()
            .flex_1()
            .min_h_0()
            .child(self.stage(cx))
            .when(!walk, |v| v.child(self.camera_controls(cx)));
        let mut main = v_flex()
            .flex_1()
            .min_h_0()
            .min_w_0()
            .rounded_xl()
            .overflow_hidden()
            .border_1()
            .border_color(levels.border)
            .bg(levels.card)
            .child(self.tools(cx))
            .child(canvas);
        if !walk {
            main = main.child(self.controls(doc, cx));
        }
        let mut body = h_flex()
            .items_stretch()
            .flex_1()
            .min_h_0()
            .px(layout.inset())
            .child(main);
        let showing = !self.collapsed && !walk;
        if let Some(progress) =
            axlauncher_ui::motion::surface_progress("workshop-dock", showing, window, cx)
        {
            let available = f32::from(layout.content_width());
            let width = (available * 0.32)
                .clamp(242., 332.)
                .min((available - 320.).max(0.));
            body = body.gap(px(12. * progress)).child(
                div()
                    .debug_selector(|| "workshop-dock-clip".into())
                    .relative()
                    .w(px(width * progress))
                    .overflow_hidden()
                    .opacity(progress)
                    .flex_shrink_0()
                    .child(
                        div()
                            .absolute()
                            .right_0()
                            .w(px(width))
                            .h_full()
                            .child(self.inspector(doc, cx)),
                    ),
            );
        }
        let file = Self::document_bar(doc, layout, cx);
        v_flex().flex_1().min_h_0().pb_4().child(file).child(body)
    }
}
impl Workshop {
    fn measurement(row: Div, e: &Editor, cx: &Context<'_, Self>) -> Div {
        let mut points = v_flex()
            .flex_1()
            .min_w_0()
            .text_xs()
            .text_color(cx.theme().muted_foreground);
        for (point, (_, [x, y, z])) in ["A", "B"].into_iter().zip(&e.measure) {
            points = points.child(div().truncate().child(format!("{point}   {x}, {y}, {z}")));
        }
        let mut row = row.child(points);
        if let [a, b] = e.measure.as_slice() {
            let delta = std::array::from_fn::<_, 3, _>(|i| i64::from(b.1[i]) - i64::from(a.1[i]));
            let [x, y, z] = delta;
            let distance = delta.map(|n| (n as f64).powi(2)).iter().sum::<f64>().sqrt();
            row = row.child(
                v_flex()
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(format!("{distance:.2} m")),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child(format!("Δ {x}, {y}, {z}")),
                    ),
            );
        }
        row.child(
            square_icon_button(
                "clear-measure",
                IconName::Close,
                tr(cx, "workshop.clear"),
                false,
                cx,
            )
            .on_click(cx.listener(|this, _, _, cx| {
                this.editor.measure.clear();
                this.rebuild(cx);
            })),
        )
    }
}
impl Workshop {
    fn error_row(e: String, layout: PageLayout, cx: &Context<'_, Self>) -> Div {
        h_flex()
            .px(layout.inset())
            .gap_2()
            .child(div().flex_1().text_sm().child(e))
            .child(
                action_with_id("workshop.dismiss-error", "workshop.close", false, cx).on_click(
                    cx.listener(|this, _, _, cx| {
                        this.error = None;
                        cx.notify();
                    }),
                ),
            )
    }
}

impl Workshop {
    fn document_bar(doc: &Doc, layout: PageLayout, cx: &Context<'_, Self>) -> Div {
        let levels = SurfaceLevels::current(cx);
        let [x, y, z] = doc.size();
        h_flex()
            .flex_shrink_0()
            .gap_2()
            .px(layout.inset())
            .pb_3()
            .text_sm()
            .child(
                Icon::new(DesignIcon::FileBox)
                    .size_4()
                    .text_color(levels.accent_text),
            )
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(doc.metadata().file.to_owned()),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .text_color(cx.theme().muted_foreground)
                    .child(format!("{x} × {y} × {z}")),
            )
            .child(
                square_icon_button(
                    "close-doc",
                    IconName::Close,
                    tr(cx, "workshop.close-file"),
                    false,
                    cx,
                )
                .on_click(
                    cx.listener(|this, _, _, cx| this.request_document(DocumentAction::Close, cx)),
                ),
            )
    }
}
