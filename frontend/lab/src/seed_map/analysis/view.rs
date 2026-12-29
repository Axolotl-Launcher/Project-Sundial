// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! The area pane: bounds, tabs, the run controls, progress and results.

use super::{
    AreaPanel, AreaTab, Status, chunk_count,
    results::{note, small},
};
use crate::i18n::tr;
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, AnyElement, Context, IconName, IntoElement, Label, ListOffset, ProgressState,
    QuietTabs, Render, Window, div, h_flex, motion, primary_button, quiet_progress,
    secondary_button, square_icon_button, text_input, v_flex,
};

impl AreaPanel {
    fn pick_tab(&mut self, index: usize, cx: &mut Context<'_, Self>) {
        if self.busy() {
            return;
        }
        self.scroll.reset(1);
        self.tab = if index == 1 {
            AreaTab::Loot
        } else {
            AreaTab::Ores
        };
        cx.notify();
    }

    fn match_count(&self) -> usize {
        if self.tab == AreaTab::Loot {
            self.loot.as_ref().map_or(0, |tally| tally.matches.len())
        } else {
            0
        }
    }

    fn header(&self, cx: &Context<'_, Self>) -> AnyElement {
        let close = square_icon_button(
            "area-close",
            IconName::Close,
            tr(cx, "seed-map.area.close"),
            false,
            cx,
        )
        .on_click(cx.listener(|_, _, _, cx| cx.emit(super::AnalysisAction::Close)));
        let count = self.match_count();
        let title = Label::new(tr(cx, "seed-map.area.title"))
            .font_weight(axlauncher_ui::FontWeight::BOLD)
            .truncate();
        h_flex()
            .w_full()
            .flex_shrink_0()
            .gap_1()
            .child(div().flex_1().min_w_0().child(title))
            .when(count > 0, |row| {
                let caption =
                    tr(cx, "seed-map.area.matches").replace("{count}", &count.to_string());
                row.child(small(caption, cx)).child(self.top_button(cx))
            })
            .child(close)
            .into_any_element()
    }

    fn top_button(&self, cx: &Context<'_, Self>) -> AnyElement {
        square_icon_button(
            "area-top",
            IconName::ArrowUp,
            tr(cx, "seed-map.area.top"),
            false,
            cx,
        )
        .on_click(cx.listener(|this, _, _, cx| {
            this.scroll.scroll_to(ListOffset::default());
            cx.notify();
        }))
        .into_any_element()
    }

    fn bounds(&self, cx: &Context<'_, Self>) -> AnyElement {
        let [min, max] = self.rect;
        let chunks = tr(cx, "seed-map.area.chunks")
            .replace("{count}", &chunk_count(self.rect).to_string())
            .replace("{width}", &(max[0] - min[0] + 1).to_string())
            .replace("{depth}", &(max[1] - min[1] + 1).to_string());
        v_flex()
            .gap_1()
            .child(small(
                format!("X {}…{} · Z {}…{}", min[0], max[0], min[1], max[1]),
                cx,
            ))
            .child(small(chunks, cx))
            .into_any_element()
    }

    fn tabs(&self, cx: &Context<'_, Self>) -> AnyElement {
        QuietTabs::segmented("area-tabs")
            .tab(None, tr(cx, "seed-map.area.ores"))
            .tab(None, tr(cx, "seed-map.area.loot"))
            .selected_index(usize::from(self.tab == AreaTab::Loot))
            .on_change(cx.listener(|this, index, _, cx| this.pick_tab(*index, cx)))
            .into_any_element()
    }

    fn ore_controls(&self, cx: &Context<'_, Self>) -> Vec<AnyElement> {
        let [low, high] = self.scope.heights;
        let busy = self.busy();
        let fields = h_flex()
            .gap_2()
            .child(
                div().flex_1().child(
                    text_input(&self.min_y, busy, cx)
                        .id("area-min-y")
                        .aria_label(tr(cx, "seed-map.area.min-y"))
                        .w_full(),
                ),
            )
            .child(
                div().flex_1().child(
                    text_input(&self.max_y, busy, cx)
                        .id("area-max-y")
                        .aria_label(tr(cx, "seed-map.area.max-y"))
                        .w_full(),
                ),
            );
        let valid = self.range(cx).is_some();
        let available = !self.scope.minerals.is_empty();
        let mut parts = vec![
            Label::new(tr(cx, "seed-map.area.height"))
                .text_sm()
                .into_any_element(),
            fields.into_any_element(),
        ];
        if !valid {
            let text = tr(cx, "seed-map.area.invalid-y")
                .replace("{min}", &low.to_string())
                .replace("{max}", &high.to_string());
            parts.push(small(text, cx));
        }
        if !available {
            parts.push(note(tr(cx, "seed-map.area.unavailable"), cx));
        }
        let disabled = busy || self.too_large() || !valid || !available;
        parts.push(
            primary_button("area-analyze", disabled, cx)
                .label(tr(cx, "seed-map.area.analyze"))
                .on_click(cx.listener(|this, _, _, cx| this.run(cx)))
                .into_any_element(),
        );
        parts
    }

    fn loot_controls(&self, cx: &Context<'_, Self>) -> Vec<AnyElement> {
        let busy = self.busy();
        let empty = self.query.read(cx).value().trim().is_empty();
        vec![
            text_input(&self.query, busy, cx)
                .id("area-query")
                .aria_label(tr(cx, "seed-map.area.query"))
                .w_full()
                .into_any_element(),
            primary_button("area-search", busy || self.too_large() || empty, cx)
                .label(tr(cx, "seed-map.area.search"))
                .on_click(cx.listener(|this, _, _, cx| this.run(cx)))
                .into_any_element(),
        ]
    }

    fn progress_row(&self, cx: &Context<'_, Self>) -> Option<AnyElement> {
        if !self.busy() {
            return None;
        }
        let progress = self.progress;
        let total = progress.total.max(1);
        let share = (progress.done / total as f64 * 100.) as f32;
        let key = if progress.discovering {
            "seed-map.area.discover"
        } else {
            "seed-map.area.progress"
        };
        let text = tr(cx, key)
            .replace("{done}", &(progress.done.floor() as usize).to_string())
            .replace("{total}", &progress.total.to_string());
        Some(
            v_flex()
                .gap_2()
                .child(quiet_progress(
                    "area-progress",
                    tr(cx, "seed-map.area.title"),
                    ProgressState::Determinate(share),
                    cx,
                ))
                .child(
                    h_flex()
                        .justify_between()
                        .child(Label::new(text).text_sm())
                        .child(
                            secondary_button("area-cancel", false, cx)
                                .label(tr(cx, "seed-map.area.cancel"))
                                .on_click(cx.listener(|this, _, _, cx| this.cancel(cx))),
                        ),
                )
                .into_any_element(),
        )
    }

    fn body(&self, cx: &Context<'_, Self>) -> Vec<AnyElement> {
        let mut parts = Vec::new();
        if self.too_large() {
            let text =
                tr(cx, "seed-map.area.too-large").replace("{max}", &self.max_chunks().to_string());
            parts.push(note(text, cx));
        }
        match self.tab {
            AreaTab::Ores => {
                parts.extend(self.ore_controls(cx));
                parts.extend(
                    self.ores
                        .as_ref()
                        .map(|tally| self.ore_results(tally, cx))
                        .unwrap_or_default(),
                );
            }
            AreaTab::Loot => {
                parts.extend(self.loot_controls(cx));
                parts.extend(
                    self.loot
                        .as_ref()
                        .map(|tally| self.loot_results(tally, cx))
                        .unwrap_or_default(),
                );
            }
        }
        parts.extend(self.progress_row(cx));
        let ended = match self.status {
            Status::Canceled => Some("seed-map.area.canceled"),
            Status::Failed => Some("seed-map.area.failed"),
            _ => None,
        };
        parts.extend(ended.map(|key| note(tr(cx, key), cx)));
        parts
    }

    /// The search task appends confirmed matches. Preserve the top visible result
    /// when new batches arrive or the inspector gives this panel back its viewport.
    fn results(&self, cx: &Context<'_, Self>) -> AnyElement {
        let count = 1 + self.match_count();
        let old = self.scroll.item_count();
        if old != count {
            self.scroll
                .splice(count.min(old)..old, count.saturating_sub(old));
        }
        crate::seed_map::rows::viewport(
            &self.scroll,
            cx.processor(|this, index, _, cx| this.row(index, cx)),
        )
    }

    fn row(&self, index: usize, cx: &Context<'_, Self>) -> AnyElement {
        let row = v_flex().w_full().pr_3().pb_3().gap_3();
        if index == 0 {
            return row
                .child(self.bounds(cx))
                .child(self.tabs(cx))
                .child(motion::slide_pane(
                    v_flex().gap_3().children(self.body(cx)),
                    "area-tab-content",
                    usize::from(self.tab == AreaTab::Loot),
                ))
                .into_any_element();
        }
        let Some(found) = self.loot.as_ref().and_then(|t| t.matches.get(index - 1)) else {
            return div().into_any_element();
        };
        row.child(self.match_card(index - 1, found, cx))
            .into_any_element()
    }
}

impl Render for AreaPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let panel = v_flex()
            .id("seed-map-area-analysis")
            .flex_1()
            .min_w_0()
            .min_h_0()
            .h_full()
            .p_3()
            .gap_2()
            .border_l_1()
            .border_color(cx.theme().border)
            .child(self.header(cx))
            .child(self.results(cx));
        motion::unfold_above(panel, "inspect-area", axlauncher_ui::px(8.))
    }
}
