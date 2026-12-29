// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! The centered menu reserves the same space whichever caption is expanded.

use super::{NavigationFrame, title_bar::title_tools_width};
use crate::prelude::*;
use crate::{
    ActiveTheme, App, Button, ButtonVariants, Div, Entity, FontWeight, Icon, Pixels, Placement,
    Window, div, h_flex, motion, px, tokens,
};
use gpui_kit::base::{Transition, transition};
use gpui_kit::component::button::ButtonCustomVariant;
use std::time::Duration;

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

    fn animate(&mut self, show: bool, hovered: bool, window: &mut Window, cx: &mut App) {
        let slide = Transition::new(motion::SWAP_DURATION).easing(tokens::DECELERATE_MIN);
        self.emphasis = transition(
            (self.id, "selection"),
            f32::from(self.selected),
            slide,
            window,
            cx,
        );
        let fade = Transition::new(motion::EXIT_DURATION).easing(motion::DECELERATE_MID);
        self.hover = transition(
            (self.id, "hover"),
            f32::from(hovered),
            fade.clone(),
            window,
            cx,
        );
        self.reveal = transition((self.id, "caption"), f32::from(show), fade, window, cx);
    }

    fn fit(tabs: &mut [Self], available: Pixels, adaptive: bool) {
        let count = tabs.len() as f32;
        // A reversal can leave more than one channel in flight. Normalize their sum
        // so the strip stays centered and the hovered button keeps its hit area.
        let (fixed, weight) = if adaptive {
            let sum = tabs.iter().map(|tab| tab.reveal).sum::<f32>();
            (tabs.iter().map(Tab::caption_width).max(), sum.max(1.))
        } else {
            (None, 1.)
        };
        for tab in tabs.iter_mut() {
            tab.reveal /= weight;
            tab.width = fixed.unwrap_or_else(|| tab.caption_width()) * tab.reveal;
        }
        let captions = tabs.iter().map(|tab| tab.width).sum::<Pixels>();
        let column = ((available - captions) / count).min(tokens::NAV_COMPACT_SIDE);
        // Round shared edges once. Rounding each animated width separately makes
        // the whole strip drift as multiple captions cross a pixel boundary.
        let mut edge = Pixels::ZERO;
        for tab in tabs {
            let left = edge.round();
            edge += column + tab.width;
            tab.width = edge.round() - left;
        }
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
                tokens::SELECT_WEIGHT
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
        let viewport = window.viewport_size().width;
        let separate = frame.separate == 1.;
        let path = tokens::NAV_TITLE_GUTTER + tokens::CONTROL_HEIGHT + tokens::NAV_ROW_HEIGHT;
        let start = tokens::NAV_TITLE_MIN_DRAG
            + path * f32::from(detail)
            + if cfg!(target_os = "macos") {
                super::TRAFFIC_LIGHT_INSET
            } else {
                Pixels::ZERO
            };
        let tools = title_tools_width(window);
        let minimum = required + tokens::NAV_DIVIDER;
        let room = if separate {
            viewport
        } else {
            viewport - start - tools - tokens::NAV_TITLE_TOOL_GAP - minimum
        };
        let account = frame.account.fit(room, window, cx);
        if separate {
            let gap = tokens::NAV_TITLE_GUTTER;
            return Self {
                viewport,
                start: gap,
                end: gap,
                width: viewport - gap * 2. - tokens::NAV_DIVIDER,
            };
        }
        let end = tools + account;
        let centered = viewport - end * 2.;
        // Compress the gaps before shifting an otherwise centered strip.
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

/// A measured strip of primary destinations followed by the settings group.
pub struct TopNavigation {
    tabs: Vec<Tab>,
    icon: Pixels,
    labels: bool,
    hover: Entity<Option<&'static str>>,
}

impl TopNavigation {
    pub fn new(
        destinations: impl IntoIterator<Item = (&'static str, &'static str)>,
        selected: &'static str,
        frame: &mut NavigationFrame,
        labels: bool,
        detail: bool,
        window: &mut Window,
        cx: &mut App,
    ) -> Self {
        let tabs: Vec<_> = destinations
            .into_iter()
            .map(|(id, label)| Tab::measure(id, label, id == selected, window))
            .collect();
        let icon = tokens::NAV_TITLE_ICON
            + (tokens::NAV_ICON_SIZE - tokens::NAV_TITLE_ICON) * frame.separate;
        let count = tabs.len() as f32;
        let all = tabs.iter().map(Tab::caption_width).sum::<Pixels>();
        let required = tokens::NAV_COLUMN_MIN * count + if labels { all } else { Pixels::ZERO };
        let space = MenuSpace::measure(required, detail, frame, window, cx);
        let available = space.width;
        let adaptive = all + tokens::NAV_COLUMN_MIN * count > available;
        let hover = window.use_keyed_state("top-navigation-hover", cx, |_, _| None);
        let hovered = *hover.read(cx);
        let mut menu = Self {
            tabs,
            icon,
            labels,
            hover,
        };
        let expanded = hovered.unwrap_or(selected);
        for tab in &mut menu.tabs {
            tab.animate(
                labels && (!adaptive || tab.id == expanded),
                hovered == Some(tab.id),
                window,
                cx,
            );
        }
        Tab::fit(&mut menu.tabs, available, adaptive);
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
        frame.menu_width =
            menu.tabs.iter().map(|tab| tab.width).sum::<Pixels>() + tokens::NAV_DIVIDER;
        frame.menu_left = space.left(frame.menu_width);
        menu
    }

    pub fn button(&self, index: usize, icon: Icon, name: &'static str, cx: &App) -> Button {
        let tab = &self.tabs[index];
        let theme = cx.theme();
        let hover = if tab.selected {
            theme.sidebar_accent_foreground
        } else {
            theme.foreground
        };
        let foreground = theme
            .sidebar_foreground
            .blend(theme.foreground.opacity(tab.emphasis))
            .blend(hover.opacity(tab.hover));
        let style = ButtonCustomVariant::new(cx).foreground(foreground);
        let pressed = theme.secondary_active;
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
        let content = h_flex()
            .relative()
            .size_full()
            .justify_center()
            .gap(tokens::COMPACT_INLINE_GAP * tab.reveal)
            .child(feedback)
            .child(icon.size(self.icon).flex_shrink_0())
            .when(tab.reveal > 0., |row| row.child(tab.caption()));
        let state = self.hover.clone();
        let id = tab.id;
        Button::new(id)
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
            .child(content)
    }

    pub fn row(&self, buttons: impl IntoIterator<Item = Button>, primary: usize, cx: &App) -> Div {
        let mut row = h_flex()
            .relative()
            .debug_selector(|| "top-navigation".into())
            .h_full()
            .flex_shrink_0();
        let mut offset = Pixels::ZERO;
        let mut left = Pixels::ZERO;
        let mut width = Pixels::ZERO;
        let mut total = 0.;
        for (index, button) in buttons.into_iter().enumerate() {
            let split = index == primary;
            row = row.when(split, |row| row.child(divider(cx)));
            offset += tokens::NAV_DIVIDER * f32::from(split);
            let tab = &self.tabs[index];
            let content = self.icon + tab.caption_width() * tab.reveal;
            left += (offset + (tab.width - content) / 2.) * tab.emphasis;
            width += content * tab.emphasis;
            total += tab.emphasis;
            offset += tab.width;
            row = row.child(button);
        }
        row.when(total > 0., |row| {
            row.child(
                div()
                    .debug_selector(|| "top-navigation-underline".into())
                    .absolute()
                    .bottom_0()
                    .left(left / total)
                    .w(width / total)
                    .h(tokens::NAV_UNDERLINE)
                    .opacity(total.min(1.))
                    .bg(cx.theme().primary),
            )
        })
    }
}

fn set_hover(state: &Entity<Option<&'static str>>, id: &'static str, over: bool, cx: &mut App) {
    state.update(cx, |current, cx| {
        // The previous button's leave can arrive after the next button's enter.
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
