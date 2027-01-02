// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::{
    Inspector, labels,
    projection::{Pins, landmarks},
};
use crate::i18n::tr;
use axlauncher_core::desktop::seed_map::{
    Layout,
    structure::{Insight, Landmark, LandmarkKind},
};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, AnyElement, App, Context, Disableable, IconName, Label, h_flex, secondary_button,
    square_icon_button, v_flex,
};
use std::collections::BTreeMap;

fn kind_name(kind: LandmarkKind, cx: &App) -> &'static str {
    let key = match kind {
        LandmarkKind::Vault => "seed-map.jigsaw.vault",
        LandmarkKind::OminousVault => "seed-map.jigsaw.ominous-vault",
        LandmarkKind::TrialSpawner => "seed-map.jigsaw.trial-spawner",
        LandmarkKind::Spawner => "seed-map.jigsaw.spawner",
        LandmarkKind::Chest => "seed-map.jigsaw.empty-chest",
        LandmarkKind::Barrel => "seed-map.jigsaw.empty-barrel",
        LandmarkKind::Mob => "seed-map.jigsaw.spawn",
        LandmarkKind::UnseededChest => "seed-map.jigsaw.unseeded-chest",
        LandmarkKind::DiamondBlock => "seed-map.jigsaw.diamond-block",
        LandmarkKind::LapisBlock => "seed-map.jigsaw.lapis-block",
        LandmarkKind::Tnt => "seed-map.jigsaw.tnt",
        LandmarkKind::GoldBlock => "seed-map.monument.gold",
        LandmarkKind::SpongeRoom => "seed-map.monument.sponge-room",
        LandmarkKind::ElderGuardian => "seed-map.monument.guardian",
    };
    tr(cx, key)
}

fn name(point: &Landmark, cx: &App) -> String {
    let kind = kind_name(point.kind, cx);
    if let Some(n) = point.amount
        && point.kind == LandmarkKind::SpongeRoom
    {
        return format!("{kind} · {}", sponge_count(n, cx));
    }
    match &point.mob {
        Some(mob) => format!("{kind} · {}", labels::mob(mob, cx)),
        None if point.amount.is_some_and(|n| n > 1) => {
            format!("{kind} × {}", point.amount.unwrap_or(1))
        }
        None => kind.to_owned(),
    }
}

fn sponge_count(n: u32, cx: &App) -> String {
    tr(cx, "seed-map.monument.sponges").replace("{count}", &n.to_string())
}

pub(super) fn caption(point: &Landmark, cx: &App) -> AnyElement {
    let coords = format!("X {}   Y {}   Z {}", point.x, point.y, point.z);
    v_flex()
        .min_w_0()
        .child(Label::new(name(point, cx)).text_sm())
        .child(
            Label::new(coords)
                .text_xs()
                .text_color(cx.theme().muted_foreground),
        )
        .into_any_element()
}

pub(super) fn summary(insight: &Insight, cx: &App) -> Vec<String> {
    let mut lines = Vec::new();
    if insight.professions().len() > 0 {
        lines.push(tr(cx, "seed-map.jigsaw.buildings").to_owned());
        lines.extend(
            insight
                .professions()
                .map(|(job, count)| format!("{} × {count}", labels::job(job, cx))),
        );
    }
    let mut totals = BTreeMap::new();
    let mut sponges = None;
    for point in insight.markers() {
        if point.kind == LandmarkKind::SpongeRoom
            && let Some(n) = point.amount
        {
            *sponges.get_or_insert(0) += n;
        }
        let amount = if point.kind == LandmarkKind::SpongeRoom {
            1
        } else {
            point.amount.unwrap_or(1)
        };
        *totals
            .entry((point.kind, point.mob.as_deref()))
            .or_insert(0) += amount;
    }
    lines.extend(totals.into_iter().map(|((kind, mob), count)| {
        let label = kind_name(kind, cx);
        let mob = mob
            .map(|m| format!(" · {}", labels::mob(m, cx)))
            .unwrap_or_default();
        format!("{label}{mob} × {count}")
    }));
    if let Some(count) = sponges {
        lines.push(sponge_count(count, cx));
    }
    if insight
        .markers()
        .any(|point| matches!(point.kind, LandmarkKind::Vault | LandmarkKind::OminousVault))
    {
        lines.push(tr(cx, "seed-map.jigsaw.vault-note").to_owned());
    }
    lines
}

impl Inspector {
    pub(super) fn pin_toggle(
        &self,
        pins: Pins,
        count: usize,
        cx: &Context<'_, Self>,
    ) -> AnyElement {
        let (key, on) = if pins == Pins::Containers {
            (
                "seed-map.preview.chest-xray",
                self.orbit.pins == Pins::Containers,
            )
        } else {
            (
                "seed-map.preview.landmarks",
                matches!(self.orbit.pins, Pins::Landmarks(_)),
            )
        };
        let button = if on {
            axlauncher_ui::primary_button(key, false, cx)
        } else {
            secondary_button(key, false, cx)
        };
        let next = if on { Pins::Off } else { pins };
        button
            .label(tr(cx, key).replace("{count}", &count.to_string()))
            .on_click(cx.listener(move |this, _, _, cx| this.show_pins(next, cx)))
            .into_any_element()
    }

    pub(super) fn show_pins(&mut self, pins: Pins, cx: &mut Context<'_, Self>) {
        self.orbit.pins = pins;
        self.orbit.tracked = None;
        self.redraw(cx);
    }

    pub(super) fn landmark_controls(
        &self,
        layout: &Layout,
        cx: &Context<'_, Self>,
    ) -> Option<AnyElement> {
        let Pins::Landmarks(active) = self.orbit.pins else {
            return None;
        };
        let points: Vec<_> = landmarks(layout, self.orbit).collect();
        let count = points.len();
        if count == 0 {
            return Some(
                Label::new(tr(cx, "seed-map.jigsaw.no-points"))
                    .id("seed-map-jigsaw-empty")
                    .text_xs()
                    .into_any_element(),
            );
        }
        let selected = points.iter().position(|(id, _)| *id == active).unwrap_or(0);
        let (_, point) = points[selected];
        let caption = axlauncher_ui::div()
            .min_w_0()
            .flex_1()
            .child(caption(point, cx));
        let previous = points[(selected + count - 1) % count].0;
        let next = points[(selected + 1) % count].0;
        let step = |key, icon, id| {
            square_icon_button(key, icon, tr(cx, key), false, cx)
                .disabled(count == 1)
                .on_click(
                    cx.listener(move |this, _, _, cx| this.show_pins(Pins::Landmarks(id), cx)),
                )
        };
        Some(
            h_flex()
                .gap_1()
                .child(caption)
                .child(step(
                    "seed-map.jigsaw.previous",
                    IconName::ChevronLeft,
                    previous,
                ))
                .child(
                    Label::new(format!("{} / {count}", selected + 1))
                        .id("seed-map-jigsaw-position")
                        .text_xs(),
                )
                .child(step("seed-map.jigsaw.next", IconName::ChevronRight, next))
                .into_any_element(),
        )
    }
}
