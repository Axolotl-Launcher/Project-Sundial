// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Narrow a layout's piece list without changing native IDs, camera or zoom.

use super::Inspector;
use crate::i18n::tr;
use axlauncher_core::desktop::seed_map::{
    Feature, Layout,
    structure::{Insight, LandmarkKind, MansionPart, PieceInfo},
};
use axlauncher_ui::{AnyElement, App, Context, IntoElement, ListOffset, QuietTabs, px};

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Group {
    #[default]
    All,
    Rooms,
    Secrets,
    Loot,
    Marker(LandmarkKind),
    Rare,
}

impl Group {
    fn choices(kind: Feature) -> &'static [(Self, &'static str)] {
        match kind {
            Feature::Mansion => &[
                (Self::All, "seed-map.rooms.all"),
                (Self::Rooms, "seed-map.rooms.interior"),
                (Self::Secrets, "seed-map.rooms.secret"),
                (Self::Loot, "seed-map.details.loot"),
            ],
            Feature::Monument => &[
                (Self::All, "seed-map.rooms.all"),
                (
                    Self::Marker(LandmarkKind::SpongeRoom),
                    "seed-map.rooms.sponge",
                ),
                (
                    Self::Marker(LandmarkKind::ElderGuardian),
                    "seed-map.rooms.guardian",
                ),
                (Self::Marker(LandmarkKind::GoldBlock), "seed-map.rooms.gold"),
            ],
            Feature::TrailRuins => &[
                (Self::All, "seed-map.rooms.all"),
                (Self::Loot, "seed-map.rooms.gravel"),
                (Self::Rare, "seed-map.rooms.rare"),
            ],
            _ => &[],
        }
    }

    fn matches(self, piece: &PieceInfo, insight: &Insight) -> bool {
        match self {
            Self::All => true,
            Self::Rooms => matches!(
                piece.role,
                Some(MansionPart::Secret | MansionPart::Room | MansionPart::Stairs)
            ),
            Self::Secrets => piece.role == Some(MansionPart::Secret),
            Self::Loot => {
                insight.containers().any(|c| c.piece == piece.id)
                    || insight
                        .markers()
                        .any(|m| m.piece == piece.id && m.kind == LandmarkKind::UnseededChest)
            }
            Self::Marker(kind) => insight
                .markers()
                .any(|m| m.piece == piece.id && m.kind == kind),
            Self::Rare => insight
                .containers()
                .any(|c| c.piece == piece.id && c.rare_archaeology()),
        }
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct RoomFilter {
    floor: Option<u8>,
    group: Group,
}

impl RoomFilter {
    fn order(self, layout: &Layout) -> Vec<usize> {
        if self == Self::default() {
            let mut ids: Vec<_> = (0..layout.parts.len())
                .filter(|&id| !layout.parts[id].is_guide())
                .collect();
            ids.sort_by_key(|&id| !layout.parts[id].portal);
            return ids;
        }
        layout
            .insight
            .pieces()
            .filter(|piece| self.floor.is_none_or(|level| piece.floor == Some(level)))
            .filter(|piece| self.group.matches(piece, &layout.insight))
            .map(|piece| piece.id)
            .filter(|&id| id < layout.parts.len())
            .collect()
    }
}

fn floor(level: u8, cx: &App) -> String {
    tr(cx, "seed-map.mansion.floor").replace("{floor}", &level.to_string())
}

pub(super) fn title(index: usize, label: String, data: Option<&Insight>, cx: &App) -> String {
    let Some(level) = data
        .and_then(|info| info.pieces().find(|piece| piece.id == index))
        .and_then(|piece| piece.floor)
    else {
        return label;
    };
    format!("{} · {label}", floor(level, cx))
}

pub(super) fn facts(kind: Feature, insight: &Insight, cx: &App) -> Vec<String> {
    let count = |key, n: usize| tr(cx, key).replace("{count}", &n.to_string());
    let mut lines = Vec::new();
    let total = insight.containers().len();
    if kind == Feature::Mansion {
        let secrets = insight
            .pieces()
            .filter(|piece| piece.role == Some(MansionPart::Secret))
            .count();
        lines.push(count("seed-map.mansion.secrets", secrets));
    }
    if kind == Feature::TrailRuins {
        let rare = insight
            .containers()
            .filter(|spot| spot.rare_archaeology())
            .count();
        lines.push(count("seed-map.trail.common-count", total - rare));
        lines.push(count("seed-map.trail.rare-count", rare));
    } else if kind != Feature::Monument {
        lines.push(count("seed-map.details.containers", total));
    }
    lines
}

impl Inspector {
    pub(super) fn reveal_part(&self, index: Option<usize>) {
        if self.compact || index.is_none() {
            self.part_scroll.scroll_to(ListOffset::default());
        } else if let Some(row) = self.part_order.iter().position(|&id| Some(id) == index) {
            self.part_scroll.scroll_to(ListOffset {
                item_ix: row + 1,
                offset_in_item: px(0.),
            });
        }
    }

    pub(super) fn clear_filter(&mut self) {
        self.filter = RoomFilter::default();
        self.filter_parts();
    }

    fn filter_parts(&mut self) {
        if let Some(layout) = &self.layout {
            self.part_order = self.filter.order(layout);
            // The caption and expandable details bookend the part rows.
            self.part_scroll.reset(self.part_order.len() + 2);
            self.reveal_part(None);
        }
    }

    fn floor_tabs(&self, levels: u8, cx: &Context<'_, Self>) -> AnyElement {
        let mut tabs =
            QuietTabs::segmented("piece-floors").tab(None, tr(cx, "seed-map.rooms.all-floors"));
        for level in 1..=levels {
            tabs = tabs.tab(None, floor(level, cx));
        }
        tabs.selected_index(usize::from(self.filter.floor.unwrap_or_default()))
            .on_change(cx.listener(|this, index, _, cx| {
                this.filter.floor = (*index > 0).then_some(*index as u8);
                this.filter_parts();
                cx.notify();
            }))
            .into_any_element()
    }

    pub(super) fn room_filters(
        &self,
        insight: &Insight,
        cx: &Context<'_, Self>,
    ) -> Vec<AnyElement> {
        let choices = Group::choices(self.marker.kind);
        if choices.is_empty() {
            return Vec::new();
        }
        let mut rows = Vec::new();
        if let Some(levels) = insight.pieces().filter_map(|piece| piece.floor).max() {
            rows.push(self.floor_tabs(levels, cx));
        }
        let active = choices
            .iter()
            .position(|(group, _)| *group == self.filter.group)
            .unwrap_or_default();
        let mut tabs = QuietTabs::segmented("piece-groups").selected_index(active);
        for &(_, key) in choices {
            tabs = tabs.tab(None, tr(cx, key));
        }
        rows.push(
            tabs.on_change(cx.listener(move |this, index: &usize, _, cx| {
                this.filter.group = choices[*index].0;
                this.filter_parts();
                cx.notify();
            }))
            .into_any_element(),
        );
        rows
    }
}

#[cfg(test)]
#[path = "../../../../../tests/frontend/lab/src/seed_map/details/rooms.rs"]
mod tests;
