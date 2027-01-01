// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::{
    NavigationFrame,
    title_bar::{menu_start, title_tools_width},
};
use crate::prelude::*;
use crate::{
    ActiveTheme, AnyElement, App, Button, ButtonVariants, Div, Entity, FontWeight, Icon,
    IntoElement, Pixels, Placement, Window, div, h_flex, motion, px, tokens,
};
use gpui_kit::base::{Transition, transition};
use gpui_kit::component::button::ButtonCustomVariant;
use std::time::Duration;
use underline::Underline;

mod underline;

struct Tab {
    id: &'static str,
    label: &'static str,
    text: Pixels,
    selected: bool,
    emphasis: f32,
    hover: f32,
    reveal: f32,
    width: Pixels,
}

impl Tab {
    fn measure(id: &'static str, label: &'static str, selected: bool, window: &Window) -> Self {
        let mut style = window.text_style();
        style.font_weight = FontWeight::BOLD;
        let text = window.text_system().shape_line(
            label.into(),
            tokens::SELECT_TEXT,
            &[style.to_run(label.len())],
            None,
        );
        Self {
            id,
            label,
            text: text.width.ceil(),
            selected,
            emphasis: 0.,
            hover: 0.,
            reveal: 0.,
            width: Pixels::ZERO,
        }
    }

    fn caption_width(&self) -> Pixels {
        self.text + tokens::COMPACT_INLINE_GAP
    }

    fn caption_transition() -> Transition {
        Transition::new(motion::EXIT_DURATION).easing(motion::DECELERATE_MID)
    }

    fn animate(&mut self, show: bool, hovered: bool, window: &mut Window, cx: &mut App) {
        let slide = Transition::new(motion::SWAP_DURATION).easing(motion::DECELERATE_MIN);
        self.emphasis = transition(
            (self.id, "selection"),
            f32::from(self.selected),
            slide,
            window,
            cx,
        );
        let fade = Self::caption_transition();
        self.hover = transition(
            (self.id, "hover"),
            f32::from(hovered),
            fade.clone(),
            window,
            cx,
        );
        self.reveal = transition((self.id, "caption"), f32::from(show), fade, window, cx);
    }

    fn fit(tabs: &mut [Self], available: Pixels, adaptive: bool, labels: f32) {
        let count = tabs.len() as f32;
        let (fixed, weight) = if adaptive {
            let sum = tabs.iter().map(|tab| tab.reveal).sum::<f32>();
            (
                tabs.iter().map(Tab::caption_width).max(),
                sum.max(f32::EPSILON),
            )
        } else {
            (None, 1.)
        };
        for tab in tabs.iter_mut() {
            tab.reveal = tab.reveal / weight * labels;
            tab.width = fixed.unwrap_or_else(|| tab.caption_width()) * tab.reveal;
        }
        let captions = tabs.iter().map(|tab| tab.width).sum::<Pixels>();
        let column = ((available - captions) / count).min(tokens::NAV_COMPACT_SIDE);
        let mut edge = Pixels::ZERO;
        for tab in tabs {
            let left = edge.round();
            edge += column + tab.width;
            tab.width = edge.round() - left;
        }
    }

    fn foreground(&self, cx: &App) -> crate::Hsla {
        let theme = cx.theme();
        theme
            .muted_foreground
            .blend(theme.foreground.opacity(self.emphasis.max(self.hover)))
    }

    fn caption(&self) -> Div {
        super::layout::revealing_row(self.reveal)
            .debug_selector({
                let id = self.id;
                move || format!("{id}-caption")
            })
            .flex_shrink_0()
            .relative()
            .top(tokens::NAV_TEXT_OFFSET)
            .w(self.text * self.reveal)
            .whitespace_nowrap()
            .text_size(tokens::SELECT_TEXT)
            .line_height(tokens::SELECT_LINE)
            .font_weight(if self.selected {
                FontWeight::BOLD
            } else {
                tokens::INPUT_WEIGHT
            })
            .child(self.label)
    }
}

struct MenuSpace {
    viewport: Pixels,
    start: Pixels,
    end: Pixels,
    width: Pixels,
}

impl MenuSpace {
    fn measure(
        required: Pixels,
        detail: bool,
        frame: &mut NavigationFrame,
        window: &mut Window,
        cx: &mut App,
    ) -> Self {
        let viewport = super::window_content_size(window).width;
        let start = menu_start(detail);
        let tools = title_tools_width(window);
        let minimum = required + tokens::NAV_DIVIDER;
        let room = viewport - start - tools - tokens::NAV_TITLE_TOOL_GAP - minimum;
        let account = frame.fit_account(room, window, cx);
        let end = tools + account;
        let centered = viewport - end * 2.;
        let width = centered.max(minimum).min(viewport - start - end);
        Self {
            viewport,
            start,
            end,
            width: width - tokens::NAV_DIVIDER,
        }
    }

    fn left(&self, width: Pixels) -> Pixels {
        let center = (self.viewport - width) / 2.;
        center.min(self.viewport - self.end - width).max(self.start)
    }
}

pub struct TopNavigation {
    tabs: Vec<Tab>,
    underline: Option<Underline>,
    icon: Pixels,
    labels: bool,
    active: bool,
    hover: Entity<Option<&'static str>>,
}

impl TopNavigation {
    pub fn new(
        destinations: impl IntoIterator<Item = (&'static str, &'static str)>,
        selected: &'static str,
        frame: &mut NavigationFrame,
        detail: bool,
        window: &mut Window,
        cx: &mut App,
    ) -> Self {
        let tabs: Vec<_> = destinations
            .into_iter()
            .map(|(id, label)| Tab::measure(id, label, id == selected, window))
            .collect();
        let labels = frame.shows_labels();
        let icon = tokens::NAV_TITLE_ICON;
        let count = tabs.len() as f32;
        let all = tabs.iter().map(Tab::caption_width).sum::<Pixels>();
        let required = tokens::NAV_COLUMN_MIN * count + if labels { all } else { Pixels::ZERO };
        let space = MenuSpace::measure(required, detail, frame, window, cx);
        let available = space.width;
        let adaptive = all + tokens::NAV_COLUMN_MIN * count > available;
        let hover = window.use_keyed_state("top-navigation-hover", cx, |_, _| None);
        let hovered = *hover.read(cx);
        let mut menu = Self {
            underline: tabs
                .iter()
                .position(|tab| tab.selected)
                .map(|index| Underline::follow(index, window, cx)),
            tabs,
            icon,
            labels,
            active: frame.top_is_active(),
            hover,
        };
        let expanded = hovered.unwrap_or(selected);
        for tab in &mut menu.tabs {
            tab.animate(
                !adaptive || tab.id == expanded,
                hovered == Some(tab.id),
                window,
                cx,
            );
        }
        let label_reveal = transition(
            "top-navigation-labels",
            f32::from(labels),
            Tab::caption_transition(),
            window,
            cx,
        );
        Tab::fit(&mut menu.tabs, available, adaptive, label_reveal);
        if adaptive && labels {
            let caption = menu
                .tabs
                .iter()
                .map(Tab::caption_width)
                .max()
                .unwrap_or_default();
            menu.icon = icon
                .min(((available - caption) / count).floor() - tokens::NAV_PRESS_INSET_X)
                .max(Pixels::ZERO);
        }
        let width = menu.tabs.iter().map(|tab| tab.width).sum::<Pixels>() + tokens::NAV_DIVIDER;
        frame.place_menu(space.left(width), width);
        menu
    }

    pub fn item(
        &self,
        index: usize,
        icon: Icon,
        name: &'static str,
        activate: impl FnOnce(Button) -> Button,
        cx: &App,
    ) -> AnyElement {
        let tab = &self.tabs[index];
        let foreground = tab.foreground(cx);
        let content = h_flex()
            .relative()
            .size_full()
            .justify_center()
            .gap(tokens::COMPACT_INLINE_GAP * tab.reveal);
        let fill = |row: Div| {
            row.child(
                icon.size(self.icon)
                    .flex_shrink_0()
                    .when(tab.selected && cx.theme().is_dark(), |icon| {
                        icon.text_color(crate::SurfaceLevels::current(cx).accent_text)
                    }),
            )
            .when(tab.reveal > 0., |row| row.child(tab.caption()))
        };
        if !self.active {
            return fill(content)
                .w(tab.width)
                .flex_shrink_0()
                .text_color(foreground)
                .into_any_element();
        }
        let style = ButtonCustomVariant::new(cx).foreground(foreground);
        let pressed = cx.theme().secondary_active;
        let feedback = div()
            .id("navigation-press")
            .cursor_pointer()
            .absolute()
            .top(tokens::NAV_PRESS_INSET_Y)
            .bottom(tokens::NAV_PRESS_INSET_Y)
            .left(tokens::NAV_PRESS_INSET_X)
            .right(tokens::NAV_PRESS_INSET_X)
            .rounded(tokens::SMALL_BUTTON_RADIUS)
            .group_active(tab.id, move |style| style.bg(pressed));
        let content = fill(content.child(feedback));
        let state = self.hover.clone();
        let id = tab.id;
        let button = Button::new(id)
            .group(tab.id)
            .custom(style)
            .toggled(tab.selected)
            .accessibility_label(name)
            .on_hover(move |over, _, cx| set_hover(&state, id, *over, cx))
            .w(tab.width)
            .h_full()
            .flex_shrink_0()
            .p_0()
            .rounded(tokens::SMALL_BUTTON_RADIUS)
            .when(!self.labels, |button| {
                button
                    .tooltip(name)
                    .tooltip_placement(Placement::Bottom)
                    .tooltip_show_delay(Duration::ZERO)
            })
            .child(content);
        activate(button).into_any_element()
    }

    pub fn row(
        &self,
        buttons: impl IntoIterator<Item = AnyElement>,
        primary: usize,
        cx: &App,
    ) -> Div {
        let mut row = h_flex()
            .relative()
            .debug_selector(|| "top-navigation".into())
            .h_full()
            .flex_shrink_0();
        let mut offset = Pixels::ZERO;
        let mut left = Pixels::ZERO;
        let mut right = Pixels::ZERO;
        for (index, button) in buttons.into_iter().enumerate() {
            let split = index == primary;
            row = row.when(split, |row| row.child(divider(cx)));
            offset += tokens::NAV_DIVIDER * f32::from(split);
            let tab = &self.tabs[index];
            let content = self.icon + tab.caption_width() * tab.reveal;
            let (start, end) = self.underline.map_or((0., 0.), |line| line.weights(index));
            let x = offset + (tab.width - content) / 2.;
            left += x * start;
            right += (x + content) * end;
            offset += tab.width;
            row = row.child(button);
        }
        row.when(right > left, |row| {
            row.child(
                div()
                    .debug_selector(|| "top-navigation-underline".into())
                    .absolute()
                    .bottom_0()
                    .left(left)
                    .w(right - left)
                    .h(tokens::NAV_UNDERLINE)
                    .rounded_full()
                    .bg(cx.theme().ring),
            )
        })
    }
}

fn set_hover(state: &Entity<Option<&'static str>>, id: &'static str, over: bool, cx: &mut App) {
    state.update(cx, |current, cx| {
        if over != (*current == Some(id)) {
            *current = over.then_some(id);
            cx.notify();
        }
    });
}

fn divider(cx: &App) -> Div {
    h_flex()
        .w(tokens::NAV_DIVIDER)
        .flex_shrink_0()
        .justify_center()
        .child(
            div()
                .w(px(1.))
                .h(tokens::NAV_DIVIDER_HEIGHT)
                .bg(cx.theme().border),
        )
}
