// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! A stable stage beside the skin library and the armor editor.
use super::AccountsPanel;
use crate::i18n::tr;
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, AnyElement, Context, Div, FontWeight, IntoElement, PageLayout, Render,
    ScrollableElement, Window, div, h_flex, motion, px, v_flex,
};

#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub(super) enum Section {
    #[default]
    Skins,
    Armor,
}

const TAB_TEXT: axlauncher_ui::Pixels = px(22.);
const TAB_LINE: axlauncher_ui::Pixels = px(34.);
const TAB_GAP: axlauncher_ui::Pixels = px(30.);
const TAB_RULE: axlauncher_ui::Pixels = px(3.);

impl Render for AccountsPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let layout = PageLayout::new(window);
        let inset = layout.inset();
        let section = self.appearance.section;
        let mut content = v_flex().flex_1().min_h_0();
        if section == Section::Skins {
            content = content.children(self.skin_notice(inset, cx));
        }
        content = content.child(self.section_body(layout, cx));
        if section == Section::Skins {
            content = content.children(self.skin_actions(inset, cx));
        }
        let error = self.error.clone().filter(|_| self.dialog_step().is_none());
        let panel = v_flex()
            .flex_1()
            .min_w_0()
            .h_full()
            .gap_3()
            .child(self.sections(layout, cx))
            .when_some(error, |panel, error| {
                panel.child(
                    div()
                        .pr(inset)
                        .text_sm()
                        .text_color(cx.theme().danger)
                        .child(error),
                )
            })
            .child(motion::slide_section(
                content,
                "account-section",
                section as usize,
            ));
        h_flex()
            .size_full()
            .min_h_0()
            .items_start()
            .pl(inset)
            .pt(inset)
            .gap_8()
            .child(self.player_column(layout, cx))
            .child(panel)
    }
}

/// A tab's label color and the rule under it.
fn tab_colors(active: bool, cx: &axlauncher_ui::App) -> (axlauncher_ui::Hsla, axlauncher_ui::Hsla) {
    if active {
        return (cx.theme().foreground, cx.theme().primary);
    }
    (
        cx.theme().muted_foreground,
        axlauncher_ui::transparent_black(),
    )
}

pub(super) fn stage_width(layout: PageLayout) -> axlauncher_ui::Pixels {
    (layout.content_width() * 0.46).clamp(px(300.), px(640.))
}

impl AccountsPanel {
    fn section_body(&self, layout: PageLayout, cx: &Context<'_, Self>) -> AnyElement {
        let inset = layout.inset();
        let section = self.appearance.section;
        let body = match section {
            Section::Skins => self
                .gallery(layout.content_width() - stage_width(layout), cx)
                .children(self.cape_options(cx)),
            Section::Armor => self.armor_options(cx),
        };
        let scroll_id = match section {
            Section::Skins => "skins",
            Section::Armor => "armor",
        };
        v_flex()
            .id(scroll_id)
            .debug_selector(move || scroll_id.into())
            .flex_1()
            .min_h_0()
            .overflow_y_scrollbar()
            .child(
                v_flex()
                    .w_full()
                    .pr(inset)
                    .pb_4()
                    .flex_shrink_0()
                    .child(body),
            )
            .into_any_element()
    }

    pub(super) fn section(&mut self, section: Section, cx: &mut Context<'_, Self>) {
        self.appearance.section = section;
        if section == Section::Skins {
            self.load_capes(cx);
        }
        cx.notify();
    }

    fn player_column(&self, layout: PageLayout, cx: &Context<'_, Self>) -> Div {
        v_flex()
            .relative()
            .h_full()
            .pb(layout.inset())
            .flex_shrink_0()
            .w(stage_width(layout))
            .child(
                v_flex()
                    .flex_1()
                    .min_h_0()
                    .child(self.appearance.studio.clone()),
            )
            .child(self.slot_column(cx))
    }

    /// The two sections as text tabs, with the skin tools at the row's end.
    fn sections(&self, layout: PageLayout, cx: &Context<'_, Self>) -> Div {
        let mut tabs = h_flex().gap(TAB_GAP).flex_shrink_0();
        for (section, key) in [
            (Section::Skins, "studio.library"),
            (Section::Armor, "studio.trims"),
        ] {
            let (text, rule) = tab_colors(section == self.appearance.section, cx);

            let tab = v_flex()
                .id(key)
                .debug_selector(move || key.into())
                .cursor_pointer()
                .gap_1()
                .text_size(TAB_TEXT)
                .line_height(TAB_LINE)
                .font_weight(FontWeight::BOLD)
                .text_color(text)
                .hover(|style| style.text_color(cx.theme().foreground))
                .child(tr(cx, key))
                .child(div().h(TAB_RULE).w_full().rounded_full().bg(rule))
                .on_click(cx.listener(move |panel, _, _, cx| panel.section(section, cx)));
            tabs = tabs.child(tab);
        }
        h_flex()
            .pr(layout.inset())
            .gap_3()
            .justify_between()
            .flex_wrap()
            .flex_shrink_0()
            .child(tabs)
            .when(self.appearance.section == Section::Skins, |row| {
                row.children(self.skin_tools(cx))
            })
    }
}
