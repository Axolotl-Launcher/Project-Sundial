// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

fn body_height(lead: bool) -> Pixels {
    px(if lead { 148. } else { 162. })
}

pub(super) fn news_heading(cx: &App) -> Div {
    let title = v_flex()
        .gap_1()
        .child(super::super::section_title(tr(cx, "news.title"), cx))
        .child(
            div()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child(tr(cx, "news.source")),
        );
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
        let card = |slot: usize, width, height| placeholder(slot, active, cx).w(width).h(height);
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
                .rounded(px(18.)),
        )
    } else {
        card.rounded(px(18.)).bg(cx.theme().secondary_hover)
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
        section = section.child(first.child(self.logs(side, cx, toggle, open.clone())));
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
            .bg(levels.raised)
            .overflow_hidden()
            .children(image.map(|asset| {
                img(asset)
                    .size_full()
                    .rounded_t(px(18.))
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
            .rounded(px(18.))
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
            .child(tr(cx, "news.releases"))
            .child(div().flex_1())
            .child(count.to_string());
        let limit = if self.expanded { count } else { 6 };
        let mut card = v_flex()
            .w(width)
            .p_4()
            .gap_2()
            .bg(SurfaceLevels::current(cx).card)
            .rounded(px(18.))
            .child(heading);
        for article in self.releases.iter().take(limit) {
            card = card.child(log_row(article, cx, open.clone()));
        }
        if count <= 6 {
            return card;
        }
        let label = if self.expanded {
            "news.collapse"
        } else {
            "news.all"
        };
        card = card.child(
            library::button("news-toggle", library::Tone::Plain, cx)
                .label(tr(cx, label))
                .on_click(toggle),
        );
        card
    }
}

fn log_row(article: &Article, cx: &App, open: OpenArticle) -> axlauncher_ui::Stateful<Div> {
    let url = article.url.clone();
    let badge = div()
        .w(px(54.))
        .flex_shrink_0()
        .rounded(px(7.))
        .py_1()
        .text_center()
        .text_xs()
        .bg(SurfaceLevels::current(cx).raised)
        .child(tr(cx, release(article).unwrap_or("news.stable")));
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
    h_flex()
        .id(axlauncher_ui::ElementId::Name(url.clone().into()))
        .debug_selector(|| "news-release".into())
        .rounded(px(10.))
        .px_2()
        .gap_2()
        .h(px(54.))
        .hover(|style| style.bg(cx.theme().secondary_hover))
        .cursor_pointer()
        .on_click(move |_, window, cx| open(&url, window, cx))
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
