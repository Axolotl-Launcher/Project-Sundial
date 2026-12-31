// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use axlauncher_ui::{Icon, TagKind, div, h_flex, library, px, tag};
impl DownloadsPanel {
    pub(super) fn header_tools(&self, cx: &Context<'_, Self>) -> axlauncher_ui::Div {
        let active = self.unfinished().count();
        let has_history = self.tasks.iter().any(|task| task.state().is_finished());
        let count = interpolate(
            tr(cx, "downloads.active-count"),
            &[("count", &active.to_string())],
        );
        let speed = h_flex()
            .gap_2()
            .child(
                Icon::new(DesignIcon::ArrowDownToLine)
                    .size(px(16.))
                    .text_color(cx.theme().success),
            )
            .child(
                div()
                    .text_base()
                    .font_weight(axlauncher_ui::FontWeight::BOLD)
                    .child(summary::speed_label(self.speed)),
            );
        let clear = library::button("clear-finished-downloads", library::Tone::Subtle, cx)
            .icon(DesignIcon::Trash)
            .label(tr(cx, "downloads.clear"))
            .on_click(cx.listener(Self::clear_finished));
        let limits = library::button("download-limits", library::Tone::Subtle, cx)
            .icon(DesignIcon::SlidersHorizontal)
            .label(tr(cx, "downloads.limits"))
            .on_click(cx.listener(|_, _, _, cx| cx.emit(PageRequest::Limits)));
        h_flex()
            .gap_3()
            .flex_wrap()
            .when(active > 0, |row| {
                row.child(tag("downloads-active", TagKind::Snapshot, count, cx))
            })
            .child(div().flex_1())
            .child(
                library::choice("downloads-history", self.history, cx)
                    .label(tr(cx, "downloads.history"))
                    .on_click(cx.listener(|view, _, _, cx| view.toggle_history(cx))),
            )
            .when(self.running(), |row| row.child(speed))
            .when(has_history, |row| row.child(clear))
            .child(limits)
    }
    pub(super) fn toggle_history(&mut self, cx: &mut Context<'_, Self>) {
        self.history = !self.history;
        self.refresh_sources();
        self.located = None;
        self.scroll.scroll_to_item(0);
        cx.notify();
    }
}
