// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! The dialog owns a snapshot of the sidebar release and its on-demand lookups.

use super::{
    Browse, RelationKind, Release,
    graph::{Graph, Resolution},
    indirect_relations, tr,
};
use axlauncher_core::desktop::content_catalog::{Relation, SearchTarget};
use axlauncher_ui::{
    ActiveTheme, App, AppContext, Context, Entity, FocusHandle, InputEvent, InputState,
    SliderEvent, SliderState, Task, Window, div, h_flex, open_quiet_dialog, prelude::*, px,
};
use std::collections::{BTreeMap, BTreeSet};

mod canvas;
mod layout;
mod view;
use layout::{Camera, Layout};

fn style(kind: RelationKind, cx: &App) -> (&'static str, axlauncher_ui::Hsla) {
    let (key, color) = super::style(kind, cx);
    let color = match kind {
        RelationKind::Tool => cx.theme().chart_4,
        RelationKind::Included => cx.theme().chart_3,
        RelationKind::Embedded => cx.theme().info,
        _ => color,
    };
    (key, color)
}

pub(super) fn open(
    graph: Graph,
    browse: Browse,
    version: &Release,
    window: &mut Window,
    cx: &mut App,
) {
    let title = format!("{} · {}", graph.node(0).project.name, version.label());
    let view = cx.new(|cx| Browser::new(graph, browse, version.target.clone(), window, cx));
    open_quiet_dialog(window, cx, move |dialog, window, cx| {
        let expanded = view.read(cx).expanded;
        let viewport = window.viewport_size();
        let body = view.clone();
        let width = if expanded {
            viewport.width
        } else {
            (viewport.width * 0.92).min(px(1180.))
        };
        let height = if expanded {
            viewport.height
        } else {
            (viewport.height * 0.86).min(px(780.))
        };
        let heading = h_flex()
            .gap_3()
            .min_w_0()
            .pr_8()
            .child(div().flex_none().child(tr(cx, "discover.graph.title")))
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child(title.clone()),
            );
        dialog
            .width(width)
            .h(height)
            .p_4()
            .title(heading)
            .on_ok(|_, _, _| false)
            .content(move |content, _, _| content.min_h_0().child(body.clone()))
    });
}

struct Browser {
    browse: Browse,
    target: Option<SearchTarget>,
    graph: Graph,
    requests: BTreeMap<usize, Task<()>>,
    hidden: BTreeSet<RelationKind>,
    slider: Entity<SliderState>,
    search: Entity<InputState>,
    layout: Layout,
    camera: Camera,
    focus: FocusHandle,
    expanded: bool,
    hovered: Option<usize>,
}

impl Browser {
    fn new(
        graph: Graph,
        browse: Browse,
        target: Option<SearchTarget>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Self {
        let search =
            cx.new(|cx| InputState::new(window, cx).placeholder(tr(cx, "discover.graph.search")));
        cx.subscribe(&search, |view, _, event, cx| view.search_changed(event, cx))
            .detach();
        let slider = cx.new(|_| {
            SliderState::new()
                .min(0.)
                .max(2.)
                .step(1.)
                .default_value(1.)
        });
        cx.subscribe(&slider, |view, _, event, cx| view.depth_changed(event, cx))
            .detach();
        let layout = Layout::new(graph.visible(1, &BTreeSet::new(), ""));
        Self {
            browse,
            target,
            graph,
            requests: BTreeMap::new(),
            hidden: BTreeSet::new(),
            slider,
            search,
            layout,
            camera: Camera::default(),
            focus: cx.focus_handle().tab_stop(true),
            expanded: false,
            hovered: None,
        }
    }

    fn search_changed(&mut self, event: &InputEvent, cx: &mut Context<'_, Self>) {
        if matches!(event, InputEvent::Change) {
            self.refresh(cx);
        }
    }

    fn depth_changed(&mut self, event: &SliderEvent, cx: &mut Context<'_, Self>) {
        if matches!(event, SliderEvent::Change(_)) {
            self.refresh(cx);
        }
    }

    fn depth(&self, cx: &App) -> u8 {
        self.slider.read(cx).value().end() as u8
    }

    fn refresh(&mut self, cx: &mut Context<'_, Self>) {
        self.hovered = None;
        self.camera.reset();
        self.update_graph(cx);
    }

    fn update_graph(&mut self, cx: &mut Context<'_, Self>) {
        let depth = self.depth(cx);
        if depth == 2 {
            self.resolve(cx);
        }
        let query = self.search.read(cx).value();
        self.layout = Layout::new(self.graph.visible(depth, &self.hidden, &query));
        cx.notify();
    }

    fn resolve(&mut self, cx: &mut Context<'_, Self>) {
        const PARALLEL: usize = 3;
        if self.graph.limited {
            return;
        }
        while let Some(edge) = self.next_lookup(PARALLEL) {
            let link = self.graph.relation(edge);
            let task = fetch(edge.to, link, &self.browse, self.target.clone(), cx);
            self.requests.insert(edge.to, task);
        }
    }

    fn next_lookup(&self, parallel: usize) -> Option<super::graph::Edge> {
        if self.requests.len() >= parallel {
            return None;
        }
        self.graph
            .branches(&self.hidden)
            .find(|edge| self.needs_lookup(edge.to))
    }

    fn needs_lookup(&self, index: usize) -> bool {
        let node = self.graph.node(index);
        matches!(node.state, Resolution::Unloaded)
            && !self.requests.contains_key(&index)
            && node.project.id.is_some()
            && (self.target.is_some() || node.pin.is_some())
    }

    fn toggle(&mut self, kind: RelationKind, enabled: bool, cx: &mut Context<'_, Self>) {
        if enabled {
            self.hidden.remove(&kind);
        } else {
            self.hidden.insert(kind);
        }
        self.refresh(cx);
    }

    fn retry(&mut self, cx: &mut Context<'_, Self>) {
        self.graph.retry_failed();
        self.update_graph(cx);
    }
}

fn fetch(
    index: usize,
    link: Relation,
    browse: &Browse,
    target: Option<SearchTarget>,
    cx: &mut Context<'_, Browser>,
) -> Task<()> {
    let runtime = browse.runtime.clone();
    let source = browse.provider;
    cx.spawn(async move |view, cx| {
        let result = cx
            .background_spawn(async move { indirect_relations(&runtime, source, link, target) })
            .await;
        let receive = |view: &mut Browser, cx: &mut Context<'_, Browser>| {
            view.requests.remove(&index);
            view.graph.receive(index, result);
            view.update_graph(cx);
        };
        if view.update(cx, receive).is_err() {
            tracing::debug!("Dependency browser closed during lookup");
        }
    })
}
