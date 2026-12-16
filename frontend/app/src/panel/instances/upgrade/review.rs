// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! A virtualized, filterable list of proposed mod changes.
use crate::i18n::{interpolate, tr};
use axlauncher_core::desktop::{
    content::{InstanceUpgradeMod, InstanceUpgradeModAction, InstanceUpgradeModReason},
    installation::InstanceUpgradePlan,
};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, AnyElement, App, Button, Context, DesignIcon, Div, ElementId, FontWeight, Icon,
    IntoElement, Scrollbar, Sizable, UniformListScrollHandle, div, h_flex,
    library::{self, Tone, button},
    px, uniform_list, v_flex,
};
use std::sync::Arc;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Filter {
    All,
    Attention,
    Replace,
    Keep,
}

fn category(item: &InstanceUpgradeMod) -> Filter {
    if item.keeps_unverified() || item.is_overridden() {
        return Filter::Attention;
    }
    match item.action() {
        InstanceUpgradeModAction::Disable(_) => Filter::Attention,
        InstanceUpgradeModAction::Replace(_) => Filter::Replace,
        InstanceUpgradeModAction::Keep => Filter::Keep,
    }
}

pub(super) struct ModReview {
    plan: Arc<InstanceUpgradePlan>,
    filter: Filter,
    scroll: UniformListScrollHandle,
}

impl ModReview {
    pub(super) fn new(plan: InstanceUpgradePlan) -> Self {
        Self {
            plan: Arc::new(plan),
            filter: Filter::All,
            scroll: UniformListScrollHandle::new(),
        }
    }

    pub(super) fn plan(&self) -> Arc<InstanceUpgradePlan> {
        Arc::clone(&self.plan)
    }

    fn set_blocker(&mut self, path: &str, keep: bool, cx: &mut Context<'_, Self>) {
        Arc::make_mut(&mut self.plan).set_keep_unverified(path, keep);
        cx.notify();
    }
}

impl axlauncher_ui::Render for ModReview {
    fn render(
        &mut self,
        _: &mut axlauncher_ui::Window,
        cx: &mut Context<'_, Self>,
    ) -> impl IntoElement {
        let plan = &self.plan;
        let mut body = v_flex().w_full().flex_1().min_h_0().gap_2();
        if plan.mods().is_empty() {
            return body.child(empty(tr(cx, "upgrade.no-mods"), cx));
        }
        let mut indices: Vec<_> = plan
            .mods()
            .iter()
            .enumerate()
            .filter(|(_, item)| self.filter == Filter::All || category(item) == self.filter)
            .map(|(i, _)| i)
            .collect();
        indices.sort_by_key(|i| plan.mods().get(*i).map(|item| category(item) as usize));
        body = body.child(self.review_filters(plan, cx));
        if indices.is_empty() {
            return body.child(empty(tr(cx, "library.no-results"), cx));
        }
        let list = uniform_list(
            "instance-upgrade-mods",
            indices.len(),
            cx.processor(move |editor, range: std::ops::Range<usize>, _, cx| {
                editor.visible_rows(&indices, range, cx)
            }),
        )
        .track_scroll(&self.scroll)
        .size_full();
        body.child(
            div().relative().flex_1().min_h_0().child(list).child(
                div()
                    .absolute()
                    .right_0()
                    .top_0()
                    .bottom_0()
                    .w(Scrollbar::width())
                    .child(Scrollbar::vertical(&self.scroll).viewport_from_layout()),
            ),
        )
    }
}

impl ModReview {
    fn visible_rows(
        &self,
        indices: &[usize],
        range: std::ops::Range<usize>,
        cx: &Context<'_, Self>,
    ) -> Vec<AnyElement> {
        let plan = &self.plan;
        range
            .filter_map(|pos| indices.get(pos))
            .filter_map(|ix| plan.mods().get(*ix))
            .map(|item| Self::mod_row(item, cx).into_any_element())
            .collect()
    }

    fn review_filters(&self, plan: &InstanceUpgradePlan, cx: &Context<'_, Self>) -> Div {
        let mut row = library::track(cx).flex_shrink_0();
        for (filter, key) in [
            (Filter::All, "library.all"),
            (Filter::Attention, "upgrade.attention"),
            (Filter::Replace, "upgrade.replace"),
            (Filter::Keep, "instances.upgrade.mod-keep"),
        ] {
            let count = plan
                .mods()
                .iter()
                .filter(|item| filter == Filter::All || category(item) == filter)
                .count();
            let label = format!("{}  {count}", tr(cx, key));
            row = row.child(
                library::choice(key, self.filter == filter, cx)
                    .label(label)
                    .on_click(cx.listener(move |view, _, _, cx| view.change_filter(filter, cx))),
            );
        }
        h_flex().child(row)
    }

    fn change_filter(&mut self, filter: Filter, cx: &mut Context<'_, Self>) {
        self.filter = filter;
        self.scroll = UniformListScrollHandle::new();
        cx.notify();
    }

    fn mod_row(item: &InstanceUpgradeMod, cx: &Context<'_, Self>) -> Div {
        let (icon, color) = match category(item) {
            Filter::Attention => (DesignIcon::TriangleAlert, cx.theme().warning),
            Filter::Replace => (DesignIcon::CircleArrowUp, cx.theme().foreground),
            _ => (DesignIcon::CircleCheck, cx.theme().success),
        };
        let path = item.path();
        let file = path.rsplit('/').next().unwrap_or(path).to_owned();
        let action = description(item, cx);
        let tip = format!("{path}\n{action}");
        let info = v_flex()
            .id(ElementId::Name(format!("upgrade-mod-path:{path}").into()))
            .flex_1()
            .min_w_0()
            .gap_1()
            .child(
                div()
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .truncate()
                    .child(file),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .truncate()
                    .child(action),
            )
            .tooltip(move |window, cx| axlauncher_ui::quiet_tooltip(tip.clone(), window, cx));
        div().h(px(66.)).pb(px(6.)).pr_2().child(
            h_flex()
                .size_full()
                .gap_3()
                .px_3()
                .rounded(px(12.))
                .bg(library::surface(cx))
                .child(Icon::new(icon).size(px(17.)).text_color(color))
                .child(info)
                .children(Self::blocker_override(item, cx)),
        )
    }

    fn blocker_override(item: &InstanceUpgradeMod, cx: &Context<'_, Self>) -> Option<Button> {
        let keep = item.is_overridden();
        if !keep && !matches!(item.action(), InstanceUpgradeModAction::Disable(_)) {
            return None;
        }
        let path = item.path().to_owned();
        let label = if keep {
            "instances.upgrade.mod-restore-recommendation"
        } else {
            "instances.upgrade.mod-keep-anyway"
        };
        Some(
            button(
                ElementId::Name(format!("upgrade-mod-override:{path}").into()),
                Tone::Normal,
                cx,
            )
            .label(tr(cx, label))
            .small()
            .on_click(cx.listener(move |editor, _, _, cx| editor.set_blocker(&path, !keep, cx))),
        )
    }
}

fn description(item: &InstanceUpgradeMod, cx: &App) -> String {
    match item.action() {
        InstanceUpgradeModAction::Keep if item.keeps_unverified() => {
            tr(cx, "instances.upgrade.mod-kept-unverified").to_owned()
        }
        InstanceUpgradeModAction::Keep => tr(cx, "instances.upgrade.mod-keep").to_owned(),
        InstanceUpgradeModAction::Replace(version) if item.is_overridden() => interpolate(
            tr(cx, "instances.upgrade.mod-replace-unverified"),
            &[("version", version)],
        ),
        InstanceUpgradeModAction::Replace(version) => interpolate(
            tr(cx, "instances.upgrade.mod-replace"),
            &[("version", version)],
        ),
        InstanceUpgradeModAction::Disable(reason) => tr(cx, disable_key(reason)).to_owned(),
    }
}

fn empty(label: &'static str, cx: &App) -> Div {
    v_flex()
        .flex_1()
        .items_center()
        .justify_center()
        .gap_3()
        .text_sm()
        .text_color(cx.theme().muted_foreground)
        .child(
            Icon::new(DesignIcon::CircleCheck)
                .size(px(30.))
                .text_color(cx.theme().success),
        )
        .child(label)
}
fn disable_key(reason: InstanceUpgradeModReason) -> &'static str {
    match reason {
        InstanceUpgradeModReason::Vanilla => "instances.upgrade.mod-vanilla",
        InstanceUpgradeModReason::Unidentified => "instances.upgrade.mod-unidentified",
        InstanceUpgradeModReason::CatalogUnavailable => "instances.upgrade.mod-offline",
        InstanceUpgradeModReason::NoCompatibleDownload => "instances.upgrade.mod-incompatible",
        InstanceUpgradeModReason::DependencyConflict => "instances.upgrade.mod-dependency",
    }
}
