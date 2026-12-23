// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Controls and feedback around the dependency graph.

use super::{Browser, RelationKind, Resolution, style, tr};
use axlauncher_ui::{
    ActiveTheme, Button, ButtonVariants, Context, DesignIcon, Div, IntoElement, QuietSwitch,
    Render, Sizable, Slider, Window, div, h_flex, prelude::*, search_input, v_flex,
};

impl Browser {
    fn toolbar(&self, cx: &Context<'_, Self>) -> Div {
        let label = tr(cx, "discover.graph.depth");
        h_flex()
            .flex_none()
            .gap_3()
            .text_sm()
            .child(div().flex_none().child(label))
            .child(
                div()
                    .id("graph-depth")
                    .debug_selector(|| "graph-depth".into())
                    .w_24()
                    .child(Slider::new(&self.slider).accessibility_label(label)),
            )
            .child(div().w_4().child(self.depth(cx).to_string()))
            .child(div().flex_1().min_w_0())
            .child(
                div()
                    .id("graph-search")
                    .debug_selector(|| "graph-search".into())
                    .w_56()
                    .min_w_0()
                    .child(search_input(&self.search, true, false, cx).cleanable(true)),
            )
    }

    fn filters(&self, cx: &Context<'_, Self>) -> Div {
        let kinds = self.graph.kinds(self.depth(cx));
        h_flex()
            .flex_wrap()
            .gap_3()
            .min_w_0()
            .children(kinds.into_iter().map(|kind| self.filter(kind, cx)))
    }

    fn filter(&self, kind: RelationKind, cx: &Context<'_, Self>) -> impl IntoElement + use<> {
        let (key, color) = style(kind, cx);
        let enabled = !self.hidden.contains(&kind);
        let toggle = QuietSwitch::new(key, tr(cx, key), enabled)
            .on_change(cx.listener(move |view, next, _, cx| view.toggle(kind, *next, cx)));
        h_flex()
            .id(key)
            .gap_1()
            .debug_selector(move || format!("graph-filter:{key}"))
            .child(div().size_2().rounded_full().bg(color))
            .child(toggle)
    }

    fn status(&self, cx: &Context<'_, Self>) -> Option<Div> {
        let deep = self.depth(cx) == 2;
        let failed = deep
            && self
                .graph
                .branches(&self.hidden)
                .any(|e| matches!(self.graph.node(e.to).state, Resolution::Failed));
        let loading = deep
            && self
                .graph
                .branches(&self.hidden)
                .any(|e| self.requests.contains_key(&e.to));
        let empty = self.layout.edges.is_empty() && !self.search.read(cx).value().trim().is_empty();
        let message = if failed {
            Some("discover.related.failed")
        } else if loading {
            Some("discover.related.loading")
        } else if empty {
            Some("discover.graph.empty")
        } else if deep
            && self.target.is_none()
            && self
                .graph
                .branches(&self.hidden)
                .any(|edge| self.graph.node(edge.to).pin.is_none())
        {
            Some("discover.graph.missing-target")
        } else {
            None
        };
        if !self.graph.limited && message.is_none() {
            return None;
        }
        let limit = self.graph.limited.then(|| {
            div()
                .id("graph-limit")
                .debug_selector(|| "graph-limit".into())
                .child(tr(cx, "discover.graph.limit"))
        });
        Some(
            h_flex()
                .flex_none()
                .flex_wrap()
                .gap_2()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .children(limit)
                .children(message.map(|key| {
                    h_flex()
                        .gap_2()
                        .child(tr(cx, key))
                        .when(failed, |row| row.child(self.retry_button(cx)))
                })),
        )
    }

    fn retry_button(&self, cx: &Context<'_, Self>) -> Button {
        Button::new("retry-graph")
            .debug_selector(|| "retry-graph".into())
            .small()
            .ghost()
            .label(tr(cx, "home.launch.retry"))
            .on_click(cx.listener(|view, _, _, cx| view.retry(cx)))
    }

    fn controls(&self, cx: &Context<'_, Self>) -> Div {
        let button = |id: &'static str, icon, key| {
            let label = tr(cx, key);
            Button::new(id)
                .debug_selector(move || id.into())
                .small()
                .ghost()
                .icon(icon)
                .accessibility_label(label)
                .tooltip(label)
        };
        let (icon, key) = if self.expanded {
            (DesignIcon::Minimize, "discover.graph.restore")
        } else {
            (DesignIcon::Maximize, "discover.graph.maximize")
        };
        h_flex()
            .flex_none()
            .gap_1()
            .child(
                button("graph-out", DesignIcon::Minus, "discover.graph.zoom-out")
                    .on_click(cx.listener(|view, _, _, cx| view.zoom(0.8, cx))),
            )
            .child(
                button("graph-in", DesignIcon::Plus, "discover.graph.zoom-in")
                    .on_click(cx.listener(|view, _, _, cx| view.zoom(1.25, cx))),
            )
            .child(
                button("graph-fit", DesignIcon::RotateCcw, "discover.graph.fit").on_click(
                    cx.listener(|view, _, _, cx| {
                        view.camera.reset();
                        cx.notify();
                    }),
                ),
            )
            .child(
                button("graph-size", icon, key).on_click(cx.listener(|view, _, window, cx| {
                    view.expanded = !view.expanded;
                    view.camera.reset();
                    window.refresh();
                    cx.notify();
                })),
            )
    }
}

impl Render for Browser {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        v_flex()
            .size_full()
            .min_h_0()
            .gap_2()
            .child(self.toolbar(cx))
            .children(self.status(cx))
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .overflow_hidden()
                    .rounded_lg()
                    .bg(cx.theme().background)
                    .border_1()
                    .border_color(cx.theme().border)
                    .child(self.stage(window, cx)),
            )
            .child(
                h_flex()
                    .flex_none()
                    .justify_between()
                    .gap_3()
                    .child(self.filters(cx))
                    .child(self.controls(cx)),
            )
    }
}
