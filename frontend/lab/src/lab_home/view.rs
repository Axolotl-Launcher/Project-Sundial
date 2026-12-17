// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! The tool list: search and filters, then one card per tool with its cover and Enter button.

use super::{COVER_HEIGHT, COVER_WIDTH, FILTER_WIDTH, LabHome, TOOLS, Tool, category_key};
use crate::i18n::tr;
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, AnyElement, Context, Div, IconName, IntoElement, Label, PageLayout, Render,
    ScrollableElement, SurfaceLevels, TagKind, Window, compact_select, div, h_flex, img, motion,
    primary_button, px, search_input, secondary_button, square_icon_button, tag, v_flex,
};

impl LabHome {
    fn header(&self, layout: PageLayout, cx: &Context<'_, Self>) -> Div {
        let key = if TOOLS.len() == 1 {
            "lab.tool-count"
        } else {
            "lab.tool-count-plural"
        };
        let count = h_flex().child(
            Label::new(tr(cx, key).replace("{count}", &TOOLS.len().to_string()))
                .text_sm()
                .text_color(cx.theme().muted_foreground),
        );
        layout
            .header(tr(cx, "lab.title"), count, cx)
            .child(self.filters(cx))
    }

    fn filters(&self, cx: &Context<'_, Self>) -> AnyElement {
        h_flex()
            .flex_wrap()
            .gap_2()
            .child(
                div().flex_1().min_w(px(224.)).child(
                    search_input(&self.search, false, false, cx)
                        .id("lab-search")
                        .w_full(),
                ),
            )
            .child(
                div().w(px(FILTER_WIDTH)).child(
                    compact_select(&self.category, false, cx)
                        .id("lab-category")
                        .w_full(),
                ),
            )
            .child(
                div().w(px(FILTER_WIDTH)).child(
                    compact_select(&self.favorite_filter, false, cx)
                        .id("lab-favorites")
                        .w_full(),
                ),
            )
            .into_any_element()
    }

    fn card(&self, tool: Tool, cx: &Context<'_, Self>) -> AnyElement {
        let surfaces = SurfaceLevels::current(cx);
        let favorite = self.favorites.contains(&tool);
        let star_key = if favorite {
            "lab.favorite.remove"
        } else {
            "lab.favorite.add"
        };
        let star = square_icon_button(
            ("lab-favorite", tool as usize),
            IconName::Star,
            tr(cx, star_key),
            false,
            cx,
        )
        .when(favorite, |star| star.text_color(cx.theme().primary))
        .on_click(cx.listener(move |this, _, _, cx| this.toggle_favorite(tool, cx)));
        let cover = div()
            .id(("lab-cover", tool as usize))
            .flex_shrink_0()
            .w(px(COVER_WIDTH))
            .h(px(COVER_HEIGHT))
            .rounded_lg()
            .overflow_hidden()
            .bg(surfaces.raised)
            .cursor_pointer()
            .on_click(cx.listener(move |this, _, _, cx| this.enter(tool, cx)))
            .when_some(self.covers[tool as usize].clone(), |cover, image| {
                cover.child(img(image).size_full())
            });
        let enter = primary_button(("lab-enter", tool as usize), false, cx)
            .icon(IconName::ChevronRight)
            .label(tr(cx, "lab.enter"))
            .on_click(cx.listener(move |this, _, _, cx| this.enter(tool, cx)));
        let body = self.card_body(tool, enter, cx);
        h_flex()
            .id(("lab-tool", tool as usize))
            .relative()
            .items_end()
            .gap_4()
            .p_4()
            .rounded_lg()
            .border_1()
            .border_color(surfaces.border)
            .bg(surfaces.card)
            .child(cover)
            .child(body)
            .child(div().absolute().top(px(16.)).right(px(16.)).child(star))
            .into_any_element()
    }

    fn card_body(
        &self,
        tool: Tool,
        enter: axlauncher_ui::Button,
        cx: &Context<'_, Self>,
    ) -> AnyElement {
        v_flex()
            .flex_1()
            .min_w_0()
            .child(
                Label::new(tr(cx, tool.title_key()))
                    .text_lg()
                    .font_weight(axlauncher_ui::FontWeight::BOLD)
                    .truncate(),
            )
            .child(
                Label::new(tr(cx, tool.description_key()))
                    .text_sm()
                    .text_color(cx.theme().muted_foreground),
            )
            .child(div().flex_1())
            .child(
                h_flex()
                    .pt_4()
                    .justify_between()
                    .child(tag(
                        ("lab-tag", tool as usize),
                        TagKind::Neutral,
                        tr(cx, category_key(Some(tool.category()))),
                        cx,
                    ))
                    .child(enter),
            )
            .into_any_element()
    }

    fn list(&self, cx: &Context<'_, Self>) -> AnyElement {
        let tools = self.visible(cx);
        if tools.is_empty() {
            return self.empty(cx);
        }
        v_flex()
            .gap_3()
            .children(
                tools
                    .into_iter()
                    .map(|tool| self.card(tool, cx))
                    .collect::<Vec<_>>(),
            )
            .into_any_element()
    }

    fn empty(&self, cx: &Context<'_, Self>) -> AnyElement {
        let no_favorites = self.favorite_filter(cx) == super::FavoriteFilter::Favorite
            && self.favorites.is_empty();
        let key = if no_favorites {
            "lab.no-favorites"
        } else {
            "lab.no-results"
        };
        Label::new(tr(cx, key))
            .text_sm()
            .text_color(cx.theme().muted_foreground)
            .into_any_element()
    }

    /// The tool page with a way back to the list.
    fn tool_page(&self, cx: &Context<'_, Self>) -> AnyElement {
        let surfaces = SurfaceLevels::current(cx);
        let back = secondary_button("lab-back", false, cx)
            .icon(IconName::ArrowLeft)
            .label(tr(cx, "lab.back"))
            .on_click(cx.listener(|this, _, _, cx| this.back(cx)));
        v_flex()
            .size_full()
            .min_h_0()
            .child(
                h_flex()
                    .flex_shrink_0()
                    .px_4()
                    .pt_3()
                    .bg(surfaces.floor)
                    .child(back),
            )
            .child(div().flex_1().min_h_0().child(match self.last {
                Tool::SeedMap => self.seed_map.clone().into_any_element(),
                Tool::Workshop => self.workshop.clone().into_any_element(),
            }))
            .into_any_element()
    }

    fn tool_list(&self, window: &Window, cx: &Context<'_, Self>) -> AnyElement {
        let layout = PageLayout::new(window);
        v_flex()
            .id("lab-home")
            .size_full()
            .min_h_0()
            .bg(SurfaceLevels::current(cx).floor)
            .child(self.header(layout, cx))
            .child(
                v_flex()
                    .id("lab-tools")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scrollbar()
                    .child(layout.body().child(self.list(cx))),
            )
            .into_any_element()
    }
}

impl Render for LabHome {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let detail = self.tool.is_some();
        let visible = window.use_keyed_state("lab-visible-tool", cx, |_, _| detail);
        let showing_tool = if cx.reduce_motion() {
            detail
        } else {
            *visible.read(cx)
        };
        let content = if showing_tool {
            self.tool_page(cx)
        } else {
            self.tool_list(window, cx)
        };
        let slide = match (showing_tool, detail) {
            (false, true) => Some(motion::PageSlide::Forward),
            (true, false) => Some(motion::PageSlide::Back),
            _ => None,
        };
        let page = motion::drill_in(div().size_full().child(content), "lab-page", showing_tool);
        let key = ("lab-leaving", usize::from(showing_tool));
        let (page, finished) =
            motion::exit_page(div().size_full().child(page), key, slide, window, cx);
        if finished || cx.reduce_motion() && *visible.read(cx) != detail {
            visible.update(cx, |shown, _| *shown = detail);
            window.request_animation_frame();
        }
        div()
            .size_full()
            .min_h_0()
            .overflow_hidden()
            .child(page)
            .when(slide.is_some(), |host| {
                host.child(div().absolute().inset_0().occlude())
            })
    }
}
