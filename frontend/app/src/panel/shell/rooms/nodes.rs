// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::i18n::interpolate;
use axlauncher_ui::{
    Div, ElementId, Radio, RadioGroup, ScrollableElement, SurfaceLevels, px, search_input,
};
use rooms::{Probe, ProbeFailure, Selection};

impl RootView {
    fn probe_failure(reason: ProbeFailure) -> &'static str {
        match reason {
            ProbeFailure::Dns => "rooms.dns",
            ProbeFailure::NonPublic => "rooms.non-public",
            ProbeFailure::Timeout => "rooms.probe-timeout",
            ProbeFailure::Connection => "rooms.connection-failed",
            ProbeFailure::Http => "rooms.http",
            ProbeFailure::Empty => "rooms.empty",
            ProbeFailure::Invalid => "rooms.bad-response",
        }
    }

    fn probe_status(probe: Option<&Probe>, testing: bool, cx: &App) -> String {
        let probe = match probe {
            None if testing => return tr(cx, "rooms.testing").into(),
            None => return tr(cx, "rooms.untested").into(),
            Some(p) if p.is_stale() => return tr(cx, "rooms.stale").into(),
            Some(p) => p,
        };
        match probe.latency {
            Ok(d) => format!("{} ms", d.as_millis()),
            Err(e) => tr(cx, Self::probe_failure(e)).into(),
        }
    }

    fn probe_details(node: Node, probe: Option<&Probe>, cx: &App) -> String {
        let mut text = format!("{}\n{}", node.endpoint, node.source);
        let Some(p) = probe else { return text };
        let elapsed = p.checked.elapsed().as_secs().to_string();
        text.push('\n');
        text.push_str(&interpolate(
            tr(cx, "rooms.checked"),
            &[("seconds", &elapsed)],
        ));
        if p.last_success.is_some() {
            text.push_str(" · ");
            text.push_str(tr(cx, "rooms.recent"));
        }
        text
    }

    fn node_option(id: impl Into<ElementId>, selected: bool, cx: &App) -> Radio {
        Radio::new(id)
            .w_full()
            .min_w_0()
            .pl_2()
            .pr_4()
            .py_1p5()
            .items_center()
            .rounded_lg()
            .when(selected, |row| {
                row.bg(SurfaceLevels::current(cx).accent_soft)
            })
            .when(!selected, |row| {
                row.hover(|style| style.bg(cx.theme().list_hover))
            })
    }

    fn public_node(&self, node: Node, view: &Snapshot, cx: &App) -> Radio {
        let probe = view.probes.iter().find(|p| p.node == node);
        let status = Self::probe_status(probe, view.phase == Phase::Probing, cx);
        let label = format!("{} · {}", node.operator, node.id);
        let marker = match probe.filter(|p| !p.is_stale()).map(|p| p.latency) {
            Some(Ok(_)) => Some(
                Icon::new(DesignIcon::Activity)
                    .size_4()
                    .text_color(cx.theme().success),
            ),
            Some(Err(_)) => Some(
                Icon::new(DesignIcon::CircleAlert)
                    .size_4()
                    .text_color(cx.theme().warning),
            ),
            None => None,
        };
        let title = div()
            .min_w_0()
            .flex_1()
            .text_sm()
            .font_weight(FontWeight::MEDIUM)
            .child(label.clone());
        let result = h_flex()
            .gap_1()
            .debug_selector(move || format!("room-result-{}", node.id))
            .flex_shrink_0()
            .text_sm()
            .text_color(cx.theme().muted_foreground)
            .children(marker)
            .child(status.clone());
        Self::node_option(node.id, self.rooms.candidate == Some(node), cx)
            .debug_selector(move || node.id.into())
            .accessibility_label(format!("{label} · {status}"))
            .tooltip(Self::probe_details(node, probe, cx))
            .child(
                h_flex()
                    .min_w_0()
                    .w_full()
                    .gap_2()
                    .child(title)
                    .child(result),
            )
    }

    fn test_button(&self, view: &Snapshot, cx: &Context<'_, Self>) -> Button {
        let testing = view.phase == Phase::Probing;
        let (key, icon) = if testing {
            ("rooms.cancel-probe", DesignIcon::X)
        } else if view.probes.is_empty() {
            ("rooms.probe", DesignIcon::Activity)
        } else {
            ("rooms.retest", DesignIcon::RefreshCw)
        };
        button("room-probe", Tone::Normal, cx)
            .debug_selector(|| "room-probe".into())
            .disabled(view.phase == Phase::Stopping)
            .label(tr(cx, key))
            .icon(icon)
            .on_click(cx.listener(move |v, _, _, cx| v.run_probe(testing, cx)))
    }

    fn run_probe(&mut self, cancel: bool, cx: &mut Context<'_, Self>) {
        if cancel {
            rooms::stop(&self.events);
            cx.notify();
        } else {
            self.room_request(Request::Probe, cx);
        }
    }

    pub(super) fn node_search_changed(
        &mut self,
        _: Entity<InputState>,
        event: &InputEvent,
        cx: &mut Context<'_, Self>,
    ) {
        if matches!(event, InputEvent::Change) {
            self.rooms
                .node_scroll
                .set_offset(axlauncher_ui::Point::default());
            cx.notify();
        }
    }

    pub(super) fn room_candidates(&self, view: &Snapshot, cx: &Context<'_, Self>) -> Div {
        let panel = v_flex()
            .debug_selector(|| "room-node-panel".into())
            .w_full()
            .min_w_0()
            .pt_2()
            .gap_2();
        if self.rooms.provider == Provider::Sakura && self.rooms.node_request {
            return panel.child(self.room_progress(view.phase, cx));
        }
        let query = self
            .rooms
            .node_search
            .read(cx)
            .value()
            .trim()
            .to_lowercase();
        match self.rooms.provider {
            Provider::Terracotta => self.public_nodes(panel, &query, view, cx),
            Provider::Sakura => self.sakura_nodes(panel, &query, view, cx),
        }
    }

    fn node_toolbar(&self, action: Button, cx: &App) -> Div {
        let search = search_input(&self.rooms.node_search, true, !self.rooms.advanced, cx)
            .id("room-node-search")
            .aria_label(tr(cx, "rooms.search"))
            .cleanable(true);
        h_flex()
            .w_full()
            .gap_2()
            .child(
                div()
                    .min_w_0()
                    .flex_1()
                    .debug_selector(|| "room-node-search".into())
                    .child(search),
            )
            .child(action.flex_shrink_0().tab_stop(self.rooms.advanced))
    }

    fn node_list<T: Copy + Eq + 'static>(
        &self,
        selected: Option<T>,
        entries: Vec<(T, Radio)>,
        choose: impl Fn(&mut Self, Option<T>, &mut Context<'_, Self>) + 'static,
        cx: &Context<'_, Self>,
    ) -> Div {
        let auto = Self::node_option("auto", selected.is_none(), cx)
            .debug_selector(|| "auto".into())
            .accessibility_label(tr(cx, "rooms.auto"))
            .child(
                div()
                    .text_sm()
                    .font_weight(FontWeight::MEDIUM)
                    .child(tr(cx, "rooms.auto")),
            );
        let (ids, rows): (Vec<_>, Vec<_>) = entries.into_iter().unzip();
        let empty = ids.is_empty();
        let index = match selected {
            None => Some(0),
            Some(id) => ids.iter().position(|&item| item == id).map(|ix| ix + 1),
        };
        let options = RadioGroup::vertical("room-nodes")
            .flex_none()
            .w_full()
            .disabled(!self.rooms.advanced)
            .child(auto)
            .children(rows)
            .selected_index(index)
            .on_change(cx.listener(move |v, ix: &usize, _, cx| {
                choose(v, ix.checked_sub(1).map(|i| ids[i]), cx);
                cx.notify();
            }));
        let list = v_flex().child(options).when(empty, |col| {
            col.child(Self::room_note("library.no-results", cx))
        });
        node_viewport(list, self.rooms.node_scroll.clone())
    }

    fn public_nodes(
        &self,
        panel: Div,
        query: &str,
        view: &Snapshot,
        cx: &Context<'_, Self>,
    ) -> Div {
        let choices = Node::CATALOG
            .into_iter()
            .filter(|node| {
                query.is_empty()
                    || node.id.contains(query)
                    || node.operator.to_lowercase().contains(query)
                    || node.endpoint.to_lowercase().contains(query)
            })
            .map(|node| (node, self.public_node(node, view, cx)))
            .collect();
        let options = self.node_list(
            self.rooms.candidate,
            choices,
            |v, node, _| {
                v.rooms.candidate = node;
                v.rooms.problem = v.rooms.problem.filter(|e| *e != Failure::Node);
            },
            cx,
        );
        let non_public = view
            .probes
            .iter()
            .any(|p| !p.is_stale() && p.latency == Err(ProbeFailure::NonPublic));
        panel
            .child(self.node_toolbar(self.test_button(view, cx), cx))
            .child(options)
            .when(self.rooms.candidate.is_some(), |group| {
                group.child(Self::room_note("rooms.candidates", cx))
            })
            .when(non_public, |group| {
                group.child(Self::room_note("rooms.dns-help", cx))
            })
    }

    pub(super) fn sakura_id(&self, cx: &App) -> Option<ConnectionId> {
        self.accounts.read(cx).connections().read(cx).sakura_id()
    }

    pub(super) fn load_nodes(&mut self, cx: &mut Context<'_, Self>) {
        self.rooms.protected = true;
        self.room_request(Request::Nodes, cx);
    }

    pub(super) fn selected_sakura<'a>(
        &self,
        view: &'a Snapshot,
        cx: &App,
    ) -> Option<&'a Selection> {
        let (owner, selected) = self.rooms.selected?;
        if self.sakura_id(cx) != Some(owner) {
            return None;
        }
        view.nodes
            .iter()
            .find(|s| s.connection() == owner && s.id() == selected)
    }

    fn sakura_nodes(
        &self,
        panel: Div,
        query: &str,
        view: &Snapshot,
        cx: &Context<'_, Self>,
    ) -> Div {
        let owner = self
            .sakura_id(cx)
            .filter(|id| view.nodes.iter().any(|s| s.connection() == *id));
        let key = if owner.is_some() {
            "rooms.refresh"
        } else {
            "rooms.nodes"
        };
        let reload = Self::room_action(key, false, cx)
            .icon(DesignIcon::RefreshCw)
            .disabled(view.cleanup)
            .on_click(cx.listener(|v, _, _, cx| v.load_nodes(cx)));
        let Some(owner) = owner else {
            return panel.child(h_flex().child(reload));
        };
        let selected = self.selected_sakura(view, cx).map(Selection::id);
        let choices = view
            .nodes
            .iter()
            .filter(|s| s.connection() == owner)
            .filter(|s| {
                query.is_empty()
                    || s.name().to_lowercase().contains(query)
                    || s.host().to_lowercase().contains(query)
            })
            .map(|s| (s.id(), Self::sakura_option(s, selected == Some(s.id()), cx)))
            .collect();
        let options = self.node_list(
            selected,
            choices,
            move |v, id, cx| v.select_sakura_node(owner, id, cx),
            cx,
        );
        panel.child(self.node_toolbar(reload, cx)).child(options)
    }

    fn select_sakura_node(&mut self, owner: ConnectionId, id: Option<u32>, cx: &App) {
        if self.sakura_id(cx) != Some(owner) {
            return;
        }
        self.rooms.selected = id.map(|id| (owner, id));
        self.rooms.protected = true;
    }

    fn sakura_option(node: &Selection, selected: bool, cx: &App) -> Radio {
        let label = format!("{} · {}", node.name(), node.host());
        let title = div()
            .min_w_0()
            .flex_1()
            .truncate()
            .font_weight(FontWeight::MEDIUM)
            .child(node.name().to_owned());
        let host = div()
            .min_w_0()
            .max_w(axlauncher_ui::relative(0.5))
            .truncate()
            .text_color(cx.theme().muted_foreground)
            .child(node.host().to_owned());
        Self::node_option(("room-sakura-node", node.id() as usize), selected, cx)
            .accessibility_label(label.clone())
            .tooltip(label)
            .child(
                h_flex()
                    .w_full()
                    .min_w_0()
                    .gap_2()
                    .text_sm()
                    .child(title)
                    .child(host),
            )
    }
}

fn node_viewport(list: Div, scroll: ScrollHandle) -> Div {
    let rows = list
        .id("room-node-rows")
        .w_full()
        .max_h(px(320.))
        .overflow_y_scroll()
        .py_1()
        .restrict_scroll_to_axis()
        .track_scroll(&scroll);
    div()
        .relative()
        .w_full()
        .child(rows)
        .vertical_scrollbar(&scroll)
        .on_scroll(move |_, _, cx| {
            if scroll.max_offset().y > px(0.) {
                cx.stop_propagation();
            }
        })
}
