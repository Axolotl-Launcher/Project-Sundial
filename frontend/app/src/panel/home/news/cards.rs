// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

const CARD_RADIUS: Pixels = px(18.);

fn body_height(lead: bool) -> Pixels {
    px(if lead { 148. } else { 162. })
}

pub(super) fn news_heading(cx: &App) -> Div {
    let title = super::super::section_title(tr(cx, "news.title"), cx);
    h_flex()
        .flex_wrap()
        .gap_3()
        .justify_between()
        .child(title)
        .child(
            library::button("news-site", library::Tone::Subtle, cx)
                .icon(DesignIcon::ArrowUpRight)
                .label(tr(cx, "news.site"))
                .on_click(|_, _, cx| cx.open_url(SITE)),
        )
}

pub(super) struct Grid {
    width: Pixels,
    tile: Pixels,
    cols: usize,
}

impl Grid {
    pub(super) fn new(width: Pixels) -> Self {
        let cols = if width >= px(900.) {
            3
        } else if width >= px(560.) {
            2
        } else {
            1
        };
        let tile = ((width + GAP) / cols as f32 - GAP).floor();
        Self { width, cols, tile }
    }

    fn hero(&self) -> Pixels {
        if self.cols == 3 {
            self.tile * 2. + GAP
        } else {
            self.width
        }
    }

    pub(super) fn placeholders(
        &self,
        first: bool,
        active: bool,
        cx: &App,
    ) -> axlauncher_ui::Stateful<Div> {
        let Self { cols, tile, .. } = *self;
        let mut rows = if active {
            axlauncher_ui::skeleton_group("news-loading", tr(cx, "news.loading"))
        } else {
            v_flex()
                .id("news-placeholder")
                .debug_selector(|| "news-placeholder".into())
        }
        .gap(GAP);
        let animate = active && !axlauncher_ui::mode::reduced_motion(cx);
        let card = |slot: usize, width, height| placeholder(slot, animate, cx).w(width).h(height);
        if first && cols == 3 {
            let hero = self.hero();
            let height = hero / 2.34 + body_height(true);
            rows = rows.child(
                h_flex()
                    .gap(GAP)
                    .child(card(cols, hero, height))
                    .child(card(cols + 1, tile, height)),
            );
        }
        rows.child(
            h_flex()
                .gap(GAP)
                .children((0..cols).map(|slot| card(slot, tile, tile / 2.34 + body_height(false)))),
        )
    }
}

fn placeholder(slot: usize, active: bool, cx: &App) -> axlauncher_ui::Stateful<Div> {
    let card = div().id(("news-placeholder", slot));
    if active {
        card.child(
            axlauncher_ui::skeleton_block(cx)
                .size_full()
                .rounded(CARD_RADIUS),
        )
    } else {
        card.rounded(CARD_RADIUS).bg(cx.theme().secondary_hover)
    }
}

impl Feed {
    pub(super) fn grid(
        &self,
        mut section: Div,
        size: &Grid,
        window: &mut Window,
        cx: &mut App,
        toggle: impl Fn(&axlauncher_ui::ClickEvent, &mut Window, &mut App) + 'static,
        open: OpenArticle,
    ) -> Div {
        if self.seen.is_empty() {
            return section;
        }
        let Grid { width, tile, cols } = *size;
        let hero = size.hero();
        let mut first = h_flex().items_start().gap(GAP).flex_wrap();
        if let Some(article) = self.stories.first() {
            first = first.child(self.card(article, hero, true, window, cx, open.clone()));
        }
        let side = if cols == 3 && !self.stories.is_empty() {
            tile
        } else {
            width
        };
        let height = hero / 2.34 + body_height(true);
        section = section.child(first.child(self.logs(side, height, cx, toggle, open.clone())));
        let cards = self
            .stories
            .iter()
            .skip(1)
            .map(|a| self.card(a, tile, false, window, cx, open.clone()));
        section = section.child(h_flex().gap(GAP).flex_wrap().items_start().children(cards));
        section
    }

    fn card(
        &self,
        article: &Article,
        width: Pixels,
        lead: bool,
        window: &mut Window,
        cx: &mut App,
        open: OpenArticle,
    ) -> axlauncher_ui::Stateful<Div> {
        let url = article.url.clone();
        let image = article
            .image
            .as_deref()
            .and_then(|src| self.images.load(src, window, cx));
        let levels = SurfaceLevels::current(cx);
        let banner = div()
            .w_full()
            .h(width / 2.34)
            .flex_shrink_0()
            .rounded_t(CARD_RADIUS)
            .bg(levels.raised)
            .overflow_hidden()
            .children(image.map(|asset| {
                img(asset)
                    .size_full()
                    .rounded_t(CARD_RADIUS)
                    .object_fit(ObjectFit::Cover)
            }));
        let title = div()
            .text_size(px(if lead { 23. } else { 16. }))
            .line_height(px(if lead { 32. } else { 22. }))
            .line_clamp(if lead { 1 } else { 2 })
            .text_ellipsis()
            .font_weight(FontWeight::BOLD)
            .child(article.title.clone());
        let meta = byline(article, lead, cx);
        let mut body = v_flex().p_4().gap_1().h(body_height(lead));
        if lead {
            body = body.child(meta);
        }
        body = body.child(title);
        if !article.description.is_empty() {
            body = body.child(
                div()
                    .text_size(px(14.))
                    .line_height(px(20.))
                    .line_clamp(2)
                    .text_ellipsis()
                    .text_color(cx.theme().muted_foreground)
                    .child(article.description.clone()),
            );
        }
        if !lead {
            body = body.child(div().flex_1()).child(byline(article, false, cx));
        }
        v_flex()
            .id(axlauncher_ui::ElementId::Name(url.clone().into()))
            .when(lead, |card| card.debug_selector(|| "news-lead".into()))
            .w(width)
            .flex_shrink_0()
            .overflow_hidden()
            .rounded(CARD_RADIUS)
            .bg(levels.card)
            .hover(|style| style.bg(cx.theme().secondary_hover))
            .cursor_pointer()
            .on_click(move |_, window, cx| open(&url, window, cx))
            .child(banner)
            .child(body)
    }

    fn logs(
        &self,
        width: Pixels,
        height: Pixels,
        cx: &App,
        toggle: impl Fn(&axlauncher_ui::ClickEvent, &mut Window, &mut App) + 'static,
        open: OpenArticle,
    ) -> Div {
        let count = self.releases.len();
        let heading = h_flex()
            .gap_2()
            .font_weight(FontWeight::BOLD)
            .child(
                Icon::new(DesignIcon::RotateCcw)
                    .size(px(16.))
                    .text_color(cx.theme().primary),
            )
            .child(tr(cx, "news.releases"));
        let limit = if self.expanded { count } else { 6 };
        let mut card = v_flex()
            .w(width)
            .h(height)
            .flex_shrink_0()
            .p_4()
            .gap_2()
            .bg(SurfaceLevels::current(cx).card)
            .rounded(CARD_RADIUS)
            .child(heading);
        let rows = v_flex().gap_2().pb(px(18.)).children(
            self.releases
                .iter()
                .take(limit)
                .map(|article| log_row(article, cx, open.clone()).flex_shrink_0()),
        );
        card = card.child(
            super::super::scroll_list("news-release-scroll", rows, self.release_scroll.clone(), cx)
                .child(log_fade(cx)),
        );
        if count <= 6 {
            return card;
        }
        let label = if self.expanded {
            "news.collapse"
        } else {
            "news.all"
        };
        card = card.child(
            library::button("news-toggle", library::Tone::Normal, cx)
                .self_end()
                .flex_shrink_0()
                .rounded_full()
                .px_4()
                .icon(if self.expanded {
                    DesignIcon::ChevronUp
                } else {
                    DesignIcon::List
                })
                .label(tr(cx, label))
                .on_click(toggle),
        );
        card
    }
}

fn log_fade(cx: &App) -> Div {
    let surface = SurfaceLevels::current(cx).card;
    div()
        .absolute()
        .left_0()
        .right_0()
        .bottom_0()
        .h(px(18.))
        .bg(axlauncher_ui::linear_gradient(
            180.,
            axlauncher_ui::linear_color_stop(surface.opacity(0.), 0.),
            axlauncher_ui::linear_color_stop(surface, 1.),
        ))
}

fn log_row(article: &Article, cx: &App, open: OpenArticle) -> axlauncher_ui::Stateful<Div> {
    let url = article.url.clone();
    let channel = release(article).unwrap_or("news.stable");
    let dark = cx.theme().is_dark();
    let color = match channel {
        "news.stable" => cx.theme().success,
        "news.bedrock" => axlauncher_ui::rgb(if dark { 0x94BCFF } else { 0x2458A1 }).into(),
        "news.rc" => axlauncher_ui::rgb(if dark { 0xC6AEFF } else { 0x6842A0 }).into(),
        _ => cx.theme().sidebar_accent_foreground,
    };
    let badge = h_flex().w(px(64.)).flex_shrink_0().justify_center().child(
        div()
            .rounded_full()
            .px_2()
            .text_size(px(11.))
            .line_height(px(21.))
            .font_weight(FontWeight::SEMIBOLD)
            .bg(color.opacity(0.12))
            .text_color(color)
            .child(tr(cx, channel)),
    );
    let name = v_flex()
        .min_w_0()
        .flex_1()
        .child(
            div()
                .truncate()
                .text_sm()
                .font_weight(FontWeight::SEMIBOLD)
                .child(article.title.clone()),
        )
        .child(byline(article, false, cx));
    let base = SurfaceLevels::current(cx).raised;
    let tint = |opacity| {
        axlauncher_ui::linear_gradient(
            90.,
            axlauncher_ui::linear_color_stop(color.opacity(opacity), 0.),
            axlauncher_ui::linear_color_stop(color.opacity(0.), 0.52),
        )
    };
    let hover = tint(0.30);
    h_flex()
        .id(axlauncher_ui::ElementId::Name(url.clone().into()))
        .debug_selector(|| "news-release".into())
        .relative()
        .rounded(px(12.))
        .px_2()
        .gap_2()
        .h(px(58.))
        .bg(base.opacity(0.5))
        .hover(move |style| style.bg(hover))
        .cursor_pointer()
        .on_click(move |_, window, cx| open(&url, window, cx))
        .child(div().absolute().inset_0().rounded(px(12.)).bg(tint(0.16)))
        .child(badge)
        .child(name)
}

fn byline(article: &Article, lead: bool, cx: &App) -> Div {
    let mut parts = Vec::new();
    if !article.author.is_empty() {
        parts.push(article.author.clone());
    }
    if let Some(time) = article.time {
        parts.push(date(time, cx));
    }
    let latest = lead.then(|| {
        div()
            .bg(cx.theme().primary)
            .font_weight(FontWeight::BOLD)
            .text_color(cx.theme().primary_foreground)
            .px_2()
            .rounded(px(6.))
            .child(tr(cx, "news.latest"))
    });
    h_flex()
        .w_full()
        .text_xs()
        .gap_2()
        .text_color(cx.theme().muted_foreground)
        .children(latest)
        .child(
            div()
                .min_w_0()
                .flex_1()
                .truncate()
                .child(parts.join(tr(cx, "modpack-install.detail-separator"))),
        )
        .child(Icon::new(DesignIcon::ChevronRight).size(px(14.)))
}

fn date(time: u64, cx: &App) -> String {
    let now = recent::now();
    if now.saturating_sub(time) < 7 * 86400 {
        return recent::Ago::since(Some(time), now).text(cx);
    }
    formatted_date(time, tr(cx, "news.date")).unwrap_or_default()
}
