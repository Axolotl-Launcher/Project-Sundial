// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use axlauncher_ui::{
    ActiveTheme, AnyElement, DesignIcon, Div, FontWeight, Icon, IconName, PageLayout,
    ScrollableElement, SurfaceLevels, div, h_flex, img, library, prelude::*, px,
    square_icon_button, v_flex,
};
impl Workshop {
    pub(super) fn start(&self, layout: PageLayout, cx: &mut Context<'_, Self>) -> AnyElement {
        let mut body = layout.body().gap_3();
        if self.panel == Panel::Files {
            body = body.child(self.files(cx));
        } else {
            body = body.child(self.drop_target(layout, cx));
        }
        if self.panel != Panel::Files && !self.recent.is_empty() {
            body = body.child(self.recent_list(cx));
        }
        v_flex()
            .id("workshop-recent")
            .flex_1()
            .min_h_0()
            .overflow_y_scrollbar()
            .child(body)
            .into_any_element()
    }
    fn drop_target(&self, layout: PageLayout, cx: &Context<'_, Self>) -> Div {
        let compact = layout.content_width() < px(650.);
        let empty = self.recent.is_empty();
        let width = if compact {
            128.
        } else if empty {
            228.
        } else {
            172.
        };
        let levels = SurfaceLevels::current(cx);
        h_flex()
            .debug_selector(|| "workshop-drop".into())
            .w_full()
            .justify_center()
            .rounded_xl()
            .bg(levels.card)
            .border_1()
            .border_color(levels.border)
            .gap(if compact { px(20.) } else { px(48.) })
            .py(if empty { px(48.) } else { px(20.) })
            .children(self.cottage.clone().map(|art| {
                img(art)
                    .w(px(width))
                    .h(px(width * 448. / 494.))
                    .flex_shrink_0()
            }))
            .child(
                v_flex()
                    .gap_2()
                    .child(
                        div()
                            .text_xl()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(tr(cx, "workshop.drop")),
                    )
                    .child(
                        div()
                            .text_sm()
                            .text_color(cx.theme().muted_foreground)
                            .child("Litematica  ·  Sponge v2 / v3"),
                    )
                    .child(self.open_actions(false, cx).pt_3()),
            )
    }
    fn recent_row(i: usize, path: PathBuf, cx: &Context<'_, Self>) -> Div {
        let file = path.clone();
        let open = path.clone();
        let levels = SurfaceLevels::current(cx);
        let main = h_flex()
            .id(("recent", i))
            .flex_1()
            .min_w_0()
            .py_3()
            .gap_3()
            .cursor_pointer()
            .hover(move |s| s.text_color(levels.accent_text))
            .child(
                Icon::new(DesignIcon::FileBox)
                    .size_5()
                    .text_color(levels.accent_text),
            )
            .child(Self::recent_label(&path, cx))
            .on_click(cx.listener(move |this, _, _, cx| this.load(file.clone(), cx)));
        h_flex()
            .px_4()
            .gap_2()
            .text_sm()
            .when(i > 0, |row| row.border_t_1().border_color(levels.border))
            .child(main)
            .child(
                square_icon_button(
                    ("forget", i),
                    IconName::Close,
                    tr(cx, "workshop.remove"),
                    false,
                    cx,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.history(Some(files::Change::Remove(path.clone())), cx)
                })),
            )
            .child(
                square_icon_button(
                    ("go", i),
                    DesignIcon::ChevronRight,
                    tr(cx, "workshop.open"),
                    false,
                    cx,
                )
                .on_click(cx.listener(move |this, _, _, cx| this.load(open.clone(), cx))),
            )
    }
}

impl Workshop {
    fn recent_list(&self, cx: &Context<'_, Self>) -> Div {
        let body = v_flex().gap_2();
        let body = body.child(
            h_flex()
                .pt_2()
                .justify_between()
                .child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(tr(cx, "workshop.recent")),
                )
                .child(
                    library::button("clear-recent", library::Tone::Plain, cx)
                        .compact()
                        .label(tr(cx, "workshop.clear"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.history(Some(files::Change::Clear), cx)
                        })),
                ),
        );
        let mut rows = v_flex()
            .rounded_lg()
            .overflow_hidden()
            .bg(SurfaceLevels::current(cx).card);
        for (index, path) in self.recent.iter().enumerate() {
            rows = rows.child(Self::recent_row(index, path.clone(), cx));
        }
        body.child(rows)
    }
}

impl Workshop {
    fn recent_label(path: &std::path::Path, cx: &Context<'_, Self>) -> Div {
        let label = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let parent = path.parent().unwrap_or(path).display().to_string();
        v_flex()
            .flex_1()
            .min_w_0()
            .gap_1()
            .child(
                div()
                    .truncate()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(label),
            )
            .child(
                div()
                    .text_xs()
                    .truncate()
                    .text_color(cx.theme().muted_foreground)
                    .child(parent),
            )
    }
}
