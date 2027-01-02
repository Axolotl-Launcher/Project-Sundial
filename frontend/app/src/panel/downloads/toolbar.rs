// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use axlauncher_ui::{ButtonVariants, Icon, Sizable, div, h_flex, px};
impl DownloadsPanel {
    pub(super) fn fold_control(
        &self,
        task: &TaskSnapshot,
        actions: &mut Vec<Button>,
        cx: &Context<'_, Self>,
    ) -> bool {
        let id = task.id();
        let collapsed = self
            .folds
            .get(&id)
            .copied()
            .unwrap_or(task.state() != TaskState::Running);
        if task.stages().is_empty() {
            return collapsed;
        }
        let (icon, tip) = if collapsed {
            (DesignIcon::ChevronDown, "downloads.expand")
        } else {
            (DesignIcon::ChevronUp, "downloads.collapse")
        };
        actions.push(
            Button::new("toggle-download-stages")
                .icon(icon)
                .tooltip(tr(cx, tip))
                .on_click(cx.listener(move |view, _, _, cx| {
                    view.folds.insert(id, !collapsed);
                    cx.notify();
                })),
        );
        collapsed
    }
    fn clear_finished(
        &mut self,
        _: &axlauncher_ui::ClickEvent,
        _: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.center.clear_finished();
        self.folds.retain(|id, _| {
            self.tasks
                .iter()
                .any(|task| task.id() == *id && !task.state().is_finished())
        });
        if !self.running() {
            self.artwork.clear(cx);
        }
        self.refresh(cx);
    }

    pub(super) fn refresh_sources(&mut self) {
        if self.visible && !self.history && self.sampler.is_some() {
            self.sources = downloads::source_status();
        } else {
            self.sources.clear();
        }
    }

    fn speed_readout(&self, cx: &Context<'_, Self>) -> axlauncher_ui::Div {
        h_flex()
            .gap_2()
            .child(
                Icon::new(DesignIcon::ArrowDownToLine)
                    .size(px(16.))
                    .text_color(cx.theme().success),
            )
            .child(
                div()
                    .w(px(115.))
                    .text_base()
                    .font_weight(axlauncher_ui::FontWeight::BOLD)
                    .child(summary::speed_label(self.speed)),
            )
    }

    pub(super) fn header_tools(&self, cx: &Context<'_, Self>) -> axlauncher_ui::Div {
        let active = self.unfinished().count();
        let has_history = self.tasks.iter().any(|task| task.state().is_finished());
        let count = interpolate(
            tr(cx, "downloads.active-count"),
            &[("count", &active.to_string())],
        );
        let clear = Button::new("clear-finished-downloads")
            .small()
            .ghost()
            .icon(DesignIcon::Trash)
            .tooltip(tr(cx, "downloads.clear"))
            .on_click(cx.listener(Self::clear_finished));
        let limits = Button::new("download-limits")
            .small()
            .ghost()
            .icon(DesignIcon::SlidersHorizontal)
            .tooltip(tr(cx, "downloads.limits"))
            .on_click(cx.listener(|_, _, _, cx| cx.emit(PageRequest::Limits)));
        h_flex()
            .gap_2()
            .flex_wrap()
            .when(active > 0, |row| {
                row.child(
                    Label::new(count)
                        .text_sm()
                        .text_color(cx.theme().muted_foreground),
                )
            })
            .when(self.running(), |row| row.child(self.speed_readout(cx)))
            .child(div().flex_1())
            .child(
                Button::new("downloads-history")
                    .small()
                    .ghost()
                    .icon(DesignIcon::Clock)
                    .toggled(self.history)
                    .label(tr(cx, "downloads.history"))
                    .on_click(cx.listener(|view, _, _, cx| view.toggle_history(cx))),
            )
            .when(!self.sources.is_empty(), |row| {
                row.child(
                    Button::new("toggle-download-sources")
                        .small()
                        .ghost()
                        .toggled(self.sources_open)
                        .icon(DesignIcon::Network)
                        .label(tr(cx, "downloads.sources.title"))
                        .on_click(cx.listener(Self::toggle_sources)),
                )
            })
            .child(div().w(px(1.)).h(px(16.)).bg(cx.theme().border))
            .child(limits)
            .when(has_history, |row| row.child(clear))
    }
    fn toggle_sources(
        &mut self,
        _: &axlauncher_ui::ClickEvent,
        _: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.sources_open = !self.sources_open;
        self.scroll.scroll_to_item(0);
        cx.notify();
    }

    pub(super) fn toggle_history(&mut self, cx: &mut Context<'_, Self>) {
        self.history = !self.history;
        self.refresh_sources();
        self.pending_scroll = None;
        self.scroll.scroll_to_item(0);
        cx.notify();
    }
}
