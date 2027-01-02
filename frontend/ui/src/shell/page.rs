// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use crate::prelude::*;
use crate::{ActiveTheme, App, Div, FontWeight, Pixels, Window, div, h_flex, px, tokens, v_flex};
use crate::{DesignIcon, Icon, IntoElement, SurfaceLevels, motion, percentage};
use gpui_kit::base::{MotionReveal, Spring, Transition, spring, transition};

const COMPACT_WIDTH: Pixels = px(900.);
const TITLE_SIZE: Pixels = px(25.);
const COMPACT_TITLE_SIZE: Pixels = px(20.);
pub(crate) const SEARCH_HEIGHT: Pixels = tokens::CONTROL_HEIGHT;

pub fn settings_disclosure<V, T: IntoElement>(
    key: &'static str,
    expanded: bool,
    trigger: impl FnOnce(Icon) -> T,
    content: impl FnOnce(&crate::Context<'_, V>) -> Div,
    window: &mut Window,
    cx: &mut crate::Context<'_, V>,
) -> Div {
    let open = spring(
        (key, "openness"),
        if expanded { 1_f32 } else { 0. },
        Spring::new(motion::ENTER_DURATION),
        window,
        cx,
    );
    let arrow = Icon::new(DesignIcon::ChevronRight)
        .size_4()
        .rotate(percentage(open * 0.25));
    let group = v_flex().w_full().flex_shrink_0().child(trigger(arrow));
    if open <= 0. {
        return group;
    }
    group.child(MotionReveal::new(
        (crate::ElementId::from(key), "links"),
        open,
        content(cx).opacity(open).into_any_element(),
    ))
}

#[derive(Clone, Copy)]
pub struct PageLayout {
    width: Pixels,
    leading: Pixels,
    compact: bool,
}

pub fn settings_transition(
    layout: PageLayout,
    titles: impl Iterator<Item = (DesignIcon, &'static str)>,
    selected: usize,
    body: Div,
    window: &mut Window,
    cx: &mut App,
) -> (Div, Div) {
    let direction = motion::ordered_slide("settings-order", selected, window, cx);
    let mut heading = div()
        .relative()
        .flex_1()
        .min_w_0()
        .h(tokens::TAB_HEIGHT)
        .overflow_hidden();
    let mut content = body;
    for (index, (icon, title)) in titles.enumerate() {
        let active = index == selected;
        let visible = transition(
            crate::ElementId::named_usize("settings-visibility", index),
            if active { 1_f32 } else { 0. },
            Transition::new(motion::ENTER_DURATION).easing(motion::DECELERATE_MIN),
            window,
            cx,
        );
        let above = index < selected || (active && matches!(direction, motion::PageSlide::Back));
        let offset = (1. - visible) * if above { -1. } else { 1. };
        if active {
            content = content.relative().top(px(44.) * offset).opacity(visible);
        }
        if visible > 0. {
            heading = heading.child(layout.moving_title(icon, title, offset, cx));
        }
    }
    (heading, content)
}

impl PageLayout {
    fn moving_title(self, icon: DesignIcon, title: &'static str, offset: f32, cx: &App) -> Div {
        let blur = if crate::mode::expensive_effects_enabled(cx) {
            offset.abs()
        } else {
            0.
        };
        let glyph = (self.content_width() >= tokens::SETTINGS_ICON_MIN_WIDTH).then(|| {
            Icon::new(icon)
                .size_6()
                .text_color(SurfaceLevels::current(cx).accent_text)
        });
        let layer = |dy: f32, alpha: f32| {
            h_flex()
                .absolute()
                .w_full()
                .gap_3()
                .top(px(22.) * offset + px(dy) * blur)
                .opacity(alpha * (1. - blur))
                .children(glyph.clone())
                .child(self.title(title, cx).min_w_0().flex_1())
        };
        let title = div().absolute().inset_0();
        if blur == 0. {
            return title.child(layer(0., 1.));
        }
        let spread = (blur * 4.).min(1.) / 64.;
        let samples = [
            (-6., 1.),
            (-4., 6.),
            (-2., 15.),
            (2., 15.),
            (4., 6.),
            (6., 1.),
        ];
        title
            .children(samples.map(|(dy, weight)| layer(dy, weight * spread)))
            .child(layer(0., 1. - 44. * spread))
    }

    pub fn new(window: &Window, cx: &App) -> Self {
        let layout = crate::NavigationLayout::current(cx);
        Self::measure(window, layout.sidebar_width(), f32::from(layout.is_top()))
    }

    pub fn for_frame(window: &Window, frame: crate::NavigationFrame) -> Self {
        Self::measure(window, frame.sidebar_width(), frame.top_progress())
    }

    fn measure(window: &Window, sidebar: Pixels, top: f32) -> Self {
        let width = crate::shell::window_content_size(window).width;
        let leading = tokens::SHELL_INSET * top;
        Self {
            width: width - sidebar - leading - tokens::SHELL_INSET,
            leading,
            compact: width < COMPACT_WIDTH,
        }
    }

    pub fn height(window: &Window) -> Pixels {
        let height = crate::shell::window_content_size(window).height;
        (height - crate::TITLE_BAR_HEIGHT - tokens::SHELL_INSET).max(Pixels::ZERO)
    }

    pub fn surface(self, content: Div, cx: &App) -> Div {
        let edge = div()
            .absolute()
            .inset_0()
            .rounded(crate::PAGE_RADIUS)
            .border_1()
            .border_color(cx.theme().sidebar_border);
        v_flex()
            .debug_selector(|| "shell-page".into())
            .relative()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .ml(self.leading)
            .mr(tokens::SHELL_INSET)
            .mb(tokens::SHELL_INSET)
            .bg(cx.theme().background)
            .rounded(crate::PAGE_RADIUS)
            .overflow_hidden()
            .when(cx.theme().is_dark(), |page| {
                page.child(crate::material::page_light())
            })
            .children(crate::material::grain(crate::PAGE_RADIUS, cx))
            .child(content)
            .child(edge)
    }

    pub fn inset(self) -> Pixels {
        if self.compact { px(16.) } else { px(28.) }
    }

    pub fn content_width(self) -> Pixels {
        self.width - self.inset() * 2.
    }

    pub fn title(self, title: &'static str, cx: &App) -> Div {
        div()
            .debug_selector(|| "page-title".into())
            .flex_shrink_0()
            .text_size(if self.compact {
                COMPACT_TITLE_SIZE
            } else {
                TITLE_SIZE
            })
            .line_height(tokens::TAB_HEIGHT)
            .font_weight(FontWeight::BOLD)
            .text_color(cx.theme().foreground)
            .child(title)
    }

    pub fn header(self, title: &'static str, tools: Div, cx: &App) -> Div {
        let row = h_flex()
            .debug_selector(|| "page-heading".into())
            .w_full()
            .items_start()
            .gap_5()
            .child(self.title(title, cx))
            .child(tools.flex_1().min_w_0().min_h(tokens::TAB_HEIGHT));
        v_flex()
            .w_full()
            .flex_shrink_0()
            .px(self.inset())
            .pt_4()
            .pb_3()
            .gap_3()
            .child(row)
    }

    pub fn catalog_header(
        self,
        title: &'static str,
        tools: Div,
        filters: Div,
        order: Div,
        cx: &App,
    ) -> Div {
        self.header(title, tools, cx)
            .child(filters.min_h(SEARCH_HEIGHT))
            .child(order.min_h(tokens::CONTROL_HEIGHT))
    }

    pub fn body(self) -> Div {
        v_flex()
            .debug_selector(|| "page-body".into())
            .w_full()
            .flex_shrink_0()
            .px(self.inset())
            .pb_4()
    }
}
