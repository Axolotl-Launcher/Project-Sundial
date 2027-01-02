// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use axlauncher_ui::{
    ActiveTheme, ClipboardItem, DesignIcon, Div, FontWeight, IconName, div, h_flex, img,
    prelude::*, square_icon_button, v_flex,
};
impl Workshop {
    pub(super) fn selection_details(
        &self,
        doc: &Doc,
        (region, pos): Block,
        cx: &Context<'_, Self>,
    ) -> Div {
        let state = &doc.palette()[doc.block(region, pos) as usize];
        let name = self
            .assets
            .as_ref()
            .map(|assets| assets.name(&state.name, crate::i18n::language(cx) == "zh-CN"))
            .unwrap_or(&state.name);
        let count = self.editor.selection.len();
        let heading = h_flex()
            .gap_2()
            .children(
                self.swatch(state)
                    .map(|image| img(image).size_10().flex_shrink_0()),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .truncate()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(name.to_owned()),
                    )
                    .child(
                        div()
                            .truncate()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child(format!("{} · {count}", tr(cx, "workshop.selected"))),
                    ),
            )
            .child(
                square_icon_button(
                    "clear-selection",
                    IconName::Close,
                    tr(cx, "workshop.clear"),
                    false,
                    cx,
                )
                .on_click(cx.listener(|this, _, _, cx| this.clear_selection(cx))),
            );
        let coordinates = Self::coordinates(doc, (region, pos), cx);
        v_flex()
            .gap_2()
            .border_b_1()
            .border_color(cx.theme().border)
            .pb_3()
            .child(heading)
            .child(coordinates)
            .child(self.selection_tools(cx))
            .child(self.properties(state, cx))
    }
    fn clear_selection(&mut self, cx: &mut Context<'_, Self>) {
        self.editor.selection = Arc::default();
        self.editor.anchor = None;
        self.rebuild(cx);
    }
    fn selection_tools(&self, cx: &Context<'_, Self>) -> Div {
        let mut group = h_flex().gap_1().flex_wrap();
        for (key, mode) in [
            ("workshop.state", "state"),
            ("workshop.layer", "layer"),
            ("workshop.connected", "connected"),
        ] {
            group = group.child(
                action(key, false, cx)
                    .on_click(cx.listener(move |this, _, _, cx| this.expand(mode, "", cx))),
            );
        }
        let actions =
            h_flex()
                .gap_1()
                .child(action("workshop.replace", true, cx).flex_1().on_click(
                    cx.listener(|this, _, window, cx| this.tab(Panel::Replace, window, cx)),
                ))
                .child(
                    square_icon_button(
                        "hide-selection",
                        IconName::EyeOff,
                        tr(cx, "workshop.hide"),
                        false,
                        cx,
                    )
                    .on_click(cx.listener(|this, _, _, cx| this.hide_selection(cx))),
                )
                .child(
                    square_icon_button(
                        "isolate-selection",
                        DesignIcon::ScanSearch,
                        tr(cx, "workshop.isolate"),
                        self.editor.filter.only.is_some(),
                        cx,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.editor.filter.only = Some(this.editor.selection.clone());
                        this.rebuild(cx);
                    })),
                )
                .child(
                    square_icon_button(
                        "delete-selection",
                        DesignIcon::Trash,
                        tr(cx, "workshop.delete"),
                        false,
                        cx,
                    )
                    .on_click(cx.listener(|this, _, _, cx| this.change(None, false, cx))),
                );
        v_flex().gap_2().child(actions).child(group)
    }
    fn hide_selection(&mut self, cx: &mut Context<'_, Self>) {
        let editor = &mut self.editor;
        Arc::make_mut(&mut editor.filter.hidden).extend(editor.selection.iter().copied());
        editor.filter.only = None;
        self.clear_selection(cx);
    }
}

impl Workshop {
    fn coordinates(doc: &Doc, (region, [x, y, z]): Block, cx: &Context<'_, Self>) -> Div {
        h_flex()
            .gap_1()
            .text_xs()
            .text_color(cx.theme().muted_foreground)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .child(format!("{} · {x}, {y}, {z}", doc.regions()[region].name)),
            )
            .child(
                square_icon_button(
                    "copy-point",
                    DesignIcon::Copy,
                    tr(cx, "workshop.copy"),
                    false,
                    cx,
                )
                .on_click(move |_, _, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(format!("{x} {y} {z}")))
                }),
            )
    }
}
