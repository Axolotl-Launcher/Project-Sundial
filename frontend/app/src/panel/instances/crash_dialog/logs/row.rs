// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::{ROW_HEIGHT, Reader, source::excerpt};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, AnyElement, App, Context, Div, Label, SurfaceLevels, div, h_flex, px,
};

fn line_number(index: usize, count: usize, cx: &App) -> Div {
    div()
        .flex_shrink_0()
        .text_right()
        .w(px(7.5 * (count.ilog10() + 1) as f32))
        .text_color(cx.theme().muted_foreground)
        .child((index + 1).to_string())
}

impl Reader {
    pub(super) fn line(&self, row: usize, cx: &Context<'_, Self>) -> Option<AnyElement> {
        let file = self.files.get(self.selected)?;
        let index = self.line_index(row)?;
        let lines = file.lines()?;
        let line = lines.get(index)?;
        let hit = self
            .matches
            .as_ref()
            .and_then(|matches| matches.hits.get(row));
        let anchor = self.anchor.as_ref().filter(|anchor| anchor.line == index);
        let highlight = hit.map_or(anchor.is_some(), |_| row == self.current);
        let offset = hit.or(anchor).map_or(0, |hit| hit.offset);
        let preview = excerpt(line, offset);
        let label = Label::new(preview)
            .id(("crash-log-text", index))
            .flex_1()
            .min_w_0()
            .truncate()
            .line_height(ROW_HEIGHT)
            .when(file.evidence() == Some(index), |label| {
                label.text_color(SurfaceLevels::current(cx).danger_text)
            })
            .when(hit.is_some(), |label| {
                label.highlights(self.input.read(cx).value().trim())
            });
        let text = h_flex()
            .w_full()
            .h(ROW_HEIGHT)
            .min_w_0()
            .gap_2()
            .pr_3()
            .line_height(ROW_HEIGHT)
            .text_size(px(12.))
            .font_family(cx.theme().mono_font_family.clone())
            .when(highlight, |row| {
                row.bg(SurfaceLevels::current(cx).accent_soft)
            })
            .child(
                div()
                    .w(px(3.))
                    .h(px(16.))
                    .rounded_full()
                    .flex_shrink_0()
                    .when(highlight, |bar| bar.bg(cx.theme().primary)),
            )
            .child(line_number(index, lines.len(), cx))
            .child(label);
        Some(text.into_any_element())
    }
}

#[cfg(test)]
#[path = "../../../../../../../tests/frontend/app/src/panel/instances/crash_dialog/logs/row.rs"]
mod tests;
