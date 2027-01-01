// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::{cell::Cell, rc::Rc};

use gpui_kit::{
    base::{ElementExt as _, Tab, Tabs},
    prelude::FluentBuilder,
};

use crate::{
    ActiveTheme, AnyElement, App, Div, ElementId, Icon, InteractiveElement, IntoElement, Palette,
    ParentElement, RenderOnce, SharedString, Styled, Window, div, h_flex,
    motion::{SelectionBounds, selection_indicator},
    px, rgba, tokens,
};

type ChangeHandler = Rc<dyn Fn(&usize, &mut Window, &mut App)>;

const SEGMENT_INSET: crate::Pixels = px(8.);
const SEGMENT_GAP: crate::Pixels = px(2.);
const FOLDER_INSET: crate::Pixels = px(14.);
const FOLDER_GAP: crate::Pixels = px(7.);
const FOLDER_ICON: crate::Pixels = px(15.);
const FOLDER_COUNT_TEXT: crate::Pixels = px(11.);
const FOLDER_COUNT_LINE: crate::Pixels = px(16.);

struct Item {
    icon: Option<Icon>,
    label: SharedString,
    count: Option<SharedString>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Shape {
    Segmented,
    Capsule,
    Folder,
}

#[derive(IntoElement)]
pub struct QuietTabs {
    id: ElementId,
    shape: Shape,
    items: Vec<Item>,
    selected: usize,
    on_change: Option<ChangeHandler>,
}

impl QuietTabs {
    pub fn segmented(id: impl Into<ElementId>) -> Self {
        Self::new(id, Shape::Segmented)
    }

    pub fn capsule(id: impl Into<ElementId>) -> Self {
        Self::new(id, Shape::Capsule)
    }

    pub fn folder(id: impl Into<ElementId>) -> Self {
        Self::new(id, Shape::Folder)
    }

    fn new(id: impl Into<ElementId>, shape: Shape) -> Self {
        Self {
            id: id.into(),
            shape,
            items: Vec::new(),
            selected: 0,
            on_change: None,
        }
    }

    pub fn tab(mut self, icon: Option<Icon>, label: impl Into<SharedString>) -> Self {
        self.items.push(Item {
            icon,
            label: label.into(),
            count: None,
        });
        self
    }

    pub fn counted_tab(
        mut self,
        icon: Option<Icon>,
        label: impl Into<SharedString>,
        count: impl Into<SharedString>,
    ) -> Self {
        self.items.push(Item {
            icon,
            label: label.into(),
            count: Some(count.into()),
        });
        self
    }

    pub fn selected_index(mut self, index: usize) -> Self {
        self.selected = index;
        self
    }

    pub fn on_change(mut self, handler: impl Fn(&usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for QuietTabs {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self {
            id,
            shape,
            items,
            selected,
            on_change,
        } = self;
        let size = items.len();
        let indicator = Rc::new(Cell::new(None));
        let tabs: Vec<AnyElement> = items
            .into_iter()
            .enumerate()
            .map(|(index, item)| {
                let tab = TabSpec {
                    id: ElementId::NamedChild(
                        std::sync::Arc::new(id.clone()),
                        index.to_string().into(),
                    ),
                    index,
                    size,
                    selected: index == selected,
                    on_change: on_change.clone(),
                };
                match shape {
                    Shape::Segmented | Shape::Capsule => segment(tab, item, &indicator, shape, cx),
                    Shape::Folder => folder_tab(tab, item, cx),
                }
            })
            .collect();
        let list = Tabs::new(id)
            .flex()
            .flex_row()
            .items_center()
            .gap(SEGMENT_GAP);
        match shape {
            Shape::Segmented | Shape::Capsule => list
                .self_start()
                .h(tokens::CONTROL_HEIGHT)
                .child(selection_indicator(indicator, tokens::CONTROL_RADIUS))
                .children(tabs)
                .into_any_element(),
            Shape::Folder => list
                .min_h(tokens::TAB_BAR_HEIGHT)
                .children(tabs)
                .into_any_element(),
        }
    }
}

struct TabSpec {
    id: ElementId,
    index: usize,
    size: usize,
    selected: bool,
    on_change: Option<ChangeHandler>,
}

fn base_tab(spec: TabSpec, label: SharedString, cx: &App) -> Tab {
    let TabSpec {
        id,
        index,
        size,
        selected,
        on_change,
    } = spec;
    Tab::new(id)
        .focus_visible(|style| style.shadow(crate::surfaces::focus_shadows(cx)))
        .disabled(on_change.is_none())
        .selected(selected)
        .accessibility_label(label)
        .set_position(index + 1, size)
        .when_some(on_change, |tab, handler| {
            tab.on_click(move |_, window, cx| handler(&index, window, cx))
        })
}

fn segment(
    spec: TabSpec,
    item: Item,
    indicator: &SelectionBounds,
    shape: Shape,
    cx: &App,
) -> AnyElement {
    let capsule = shape == Shape::Capsule;
    let colors = Palette::current(cx).colors();
    let selected = spec.selected;
    let foreground = if selected {
        cx.theme().foreground
    } else if capsule {
        cx.theme().sidebar_foreground
    } else {
        cx.theme().muted_foreground
    };
    let hover = rgba(colors.icon_button_hover);
    let show_label = selected || item.icon.is_none();
    let content = h_flex()
        .gap(tokens::COMPACT_INLINE_GAP)
        .text_color(foreground)
        .children(
            item.icon
                .map(|icon| icon.size(tokens::SEGMENT_ICON_SIZE).text_color(foreground)),
        )
        .when(show_label, |content| {
            content.child(
                div()
                    .text_size(tokens::SELECT_TEXT)
                    .line_height(tokens::SELECT_LINE)
                    .font_weight(if selected {
                        tokens::ACTION_WEIGHT
                    } else {
                        tokens::INPUT_WEIGHT
                    })
                    .child(item.label.clone()),
            )
        });
    base_tab(spec, item.label, cx)
        .h(tokens::CONTROL_HEIGHT)
        .px(if capsule { px(12.) } else { SEGMENT_INSET })
        .rounded_full()
        .when(selected, |tab| {
            let indicator = indicator.clone();
            tab.on_prepaint(move |bounds, _, _| indicator.set(Some(bounds)))
        })
        .when(!selected, |tab| tab.hover(move |style| style.bg(hover)))
        .child(content)
        .into_any_element()
}

fn folder_tab(spec: TabSpec, item: Item, cx: &App) -> AnyElement {
    let colors = Palette::current(cx).colors();
    let selected = spec.selected;
    let muted = cx.theme().muted_foreground;
    let (foreground, weight) = if selected {
        (cx.theme().foreground, tokens::ACTION_WEIGHT)
    } else {
        (muted, tokens::INPUT_WEIGHT)
    };
    let content: Div = h_flex()
        .gap(FOLDER_GAP)
        .children(
            item.icon
                .map(|icon| icon.size(FOLDER_ICON).text_color(foreground)),
        )
        .child(
            div()
                .text_size(tokens::SELECT_TEXT)
                .line_height(tokens::SELECT_LINE)
                .font_weight(weight)
                .text_color(foreground)
                .child(item.label.clone()),
        )
        .children(item.count.map(|count| {
            div()
                .text_size(FOLDER_COUNT_TEXT)
                .line_height(FOLDER_COUNT_LINE)
                .font_weight(tokens::SELECT_WEIGHT)
                .text_color(muted)
                .child(count)
        }));
    base_tab(spec, item.label, cx)
        .h(tokens::CONTROL_HEIGHT)
        .px(FOLDER_INSET)
        .rounded_full()
        .when(selected, |tab| tab.bg(cx.theme().secondary))
        .when(
            selected && cx.theme().is_dark(),
            crate::surfaces::highlight_control,
        )
        .when(!selected, |tab| {
            let hover = rgba(colors.icon_button_hover);
            tab.hover(move |style| style.bg(hover))
        })
        .child(content)
        .into_any_element()
}
