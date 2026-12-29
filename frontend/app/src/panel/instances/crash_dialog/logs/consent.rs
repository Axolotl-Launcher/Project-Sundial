// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::{File, Reader, tr};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, ClickEvent, Context, DesignIcon, Disableable, Div, Icon, Label, Window,
    compact_secondary_button, h_flex, primary_button, px,
};

impl Reader {
    pub(in super::super) fn dismiss_share(&mut self, cx: &mut Context<'_, Self>) {
        if std::mem::take(&mut self.confirming_share) {
            cx.notify();
        }
    }

    pub(super) fn cancel_or_close_search(&mut self, cx: &mut Context<'_, Self>) -> bool {
        if !self.confirming_share {
            return self.close_search(cx);
        }
        self.dismiss_share(cx);
        true
    }

    pub(super) fn share_footer(&self, file: &File, cx: &Context<'_, Self>) -> Div {
        let row = h_flex().w_full().flex_shrink_0().gap_2().text_xs();
        if self.confirming_share {
            return row
                .child(
                    Label::new(tr(cx, "log-share.mclogs-consent"))
                        .flex_1()
                        .min_w_0(),
                )
                .child(
                    primary_button("mclogs-confirm", false, cx)
                        .h(px(30.))
                        .label(tr(cx, "log-share.confirm"))
                        .on_click(cx.listener(Self::confirm_share)),
                )
                .child(
                    compact_secondary_button("mclogs-cancel", false, cx)
                        .label(tr(cx, "crash.cancel"))
                        .on_click(cx.listener(|reader, _, _, cx| reader.dismiss_share(cx))),
                );
        }
        let row = row
            .text_color(cx.theme().muted_foreground)
            .child(Icon::new(DesignIcon::ShieldCheck).size(px(15.)))
            .child(Label::new(tr(cx, "crash.local")).flex_1().min_w_0());
        if self.share.is_none() {
            return row;
        }
        row.child(
            compact_secondary_button("crash-mclogs", false, cx)
                .label(tr(cx, "log-share.mclogs"))
                .disabled(file.lines().and_then(|lines| lines.snapshot()).is_none())
                .on_click(cx.listener(|reader, _, _, cx| {
                    reader.confirming_share = true;
                    cx.notify();
                })),
        )
    }

    fn confirm_share(
        &mut self,
        event: &ClickEvent,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        // A double click on the original share action is not a second decision.
        if event.click_count() > 1 || !std::mem::take(&mut self.confirming_share) {
            return;
        }
        cx.notify();
        let log = self
            .files
            .get(self.selected)
            .and_then(File::lines)
            .and_then(|lines| lines.snapshot());
        if let (Some(share), Some(log)) = (self.share, log) {
            share(log, window, cx);
        }
    }
}

#[cfg(test)]
#[path = "../../../../../../../tests/frontend/app/src/panel/instances/crash_dialog/logs/consent.rs"]
mod tests;
