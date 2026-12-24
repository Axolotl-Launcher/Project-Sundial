// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::i18n::interpolate;
use axlauncher_ui::{Radio, RadioGroup, SurfaceLevels};
use rooms::{Probe, ProbeFailure};

impl Form {
    pub(super) fn chosen_node(&self) -> Option<Node> {
        match (self.candidate, self.invite.as_ref()) {
            (NodeChoice::Manual(node), _) => Some(node),
            (NodeChoice::Invitation, Some(Invite::Terracotta { suggestion, .. })) => *suggestion,
            _ => None,
        }
    }
}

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

    fn node_option(id: &'static str, selected: bool, cx: &App) -> Radio {
        Radio::new(id)
            .debug_selector(move || id.into())
            .w_full()
            .min_w_0()
            .px_2()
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
        let suggested = matches!(&self.rooms.invite,
            Some(Invite::Terracotta { suggestion: Some(hint), .. }) if *hint == node);
        let name = format!("{} · {}", node.operator, node.id);
        let label = if suggested {
            format!("{name} · {}", tr(cx, "rooms.suggested"))
        } else {
            name
        };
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
        let title = v_flex()
            .min_w_0()
            .flex_1()
            .child(
                div()
                    .text_sm()
                    .font_weight(FontWeight::MEDIUM)
                    .child(label.clone()),
            )
            .child(
                div()
                    .truncate()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(node.endpoint),
            );
        let result = h_flex()
            .gap_1()
            .debug_selector(move || format!("room-result-{}", node.id))
            .flex_shrink_0()
            .text_sm()
            .text_color(cx.theme().muted_foreground)
            .children(marker)
            .child(status.clone());
        Self::node_option(node.id, self.rooms.chosen_node() == Some(node), cx)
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

    pub(super) fn room_candidates(&self, view: &Snapshot, cx: &Context<'_, Self>) -> AnyElement {
        let choice = self.rooms.chosen_node();
        let auto = Self::node_option("auto", choice.is_none(), cx)
            .accessibility_label(tr(cx, "rooms.auto"))
            .child(
                div()
                    .text_sm()
                    .font_weight(FontWeight::MEDIUM)
                    .child(tr(cx, "rooms.auto")),
            );
        let index = choice
            .and_then(|n| Node::CATALOG.iter().position(|&item| item == n))
            .map_or(0, |ix| ix + 1);
        let options = RadioGroup::vertical("room-public-nodes")
            .flex_none()
            .w_full()
            .child(auto)
            .children(
                Node::CATALOG
                    .into_iter()
                    .map(|node| self.public_node(node, view, cx)),
            )
            .selected_index(Some(index))
            .on_change(cx.listener(|v, ix: &usize, _, cx| {
                v.rooms.candidate = match ix.checked_sub(1) {
                    None => NodeChoice::Automatic,
                    Some(i) => NodeChoice::Manual(Node::CATALOG[i]),
                };
                v.rooms.problem = v.rooms.problem.filter(|e| *e != Failure::Node);
                cx.notify();
            }));
        let hint = match choice {
            None => "rooms.auto-hint",
            Some(n) if n.builtin => "rooms.builtin",
            Some(_) => "rooms.extra",
        };
        let non_public = view
            .probes
            .iter()
            .any(|p| !p.is_stale() && p.latency == Err(ProbeFailure::NonPublic));
        library::settings_group_with_actions(
            tr(cx, "rooms.public-nodes"),
            DesignIcon::Network,
            Some(self.test_button(view, cx)),
            cx,
        )
        .debug_selector(|| "room-node-panel".into())
        .gap_3()
        .child(Self::room_note("rooms.candidates", cx))
        .child(options)
        .child(Self::room_note(hint, cx))
        .when(non_public, |group| {
            group.child(Self::room_note("rooms.dns-help", cx))
        })
        .into_any_element()
    }
}
