// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! How Discover lays out results: list or grid, the retained scroll offset,
//! and the grid column count measured from the available width.

use std::{cell::Cell, rc::Rc};

use axlauncher_ui::{Context, Pixels, ScrollHandle, point, px};

use super::Discover;

/// The narrowest grid card that still fits the cover, icon and action.
const MIN_CARD_WIDTH: Pixels = px(280.);
/// Space between grid cards in both directions.
pub(super) const GRID_GAP: Pixels = px(14.);
const MAX_COLUMNS: usize = 6;
/// Height of one list row; rows have a fixed height so positions map to projects.
pub(super) const LIST_ROW_HEIGHT: Pixels = px(78.);
/// Height of one grid card; the title and summary each keep to a single line.
pub(super) const CARD_HEIGHT: Pixels = px(284.);

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ResultLayout {
    List,
    Grid,
}

pub(super) struct Presentation {
    layout: ResultLayout,
    scroll: ScrollHandle,
    /// The results width from the last frame. Only a real change in the
    /// available width may reflow the grid; floating surfaces never do.
    width: Rc<Cell<Pixels>>,
    /// Whether the pending list is unfolded above the capsule.
    pub(super) selection_open: bool,
}

impl Presentation {
    pub(super) fn new(scroll: ScrollHandle) -> Self {
        Self {
            layout: ResultLayout::Grid,
            scroll,
            width: Rc::new(Cell::new(Pixels::ZERO)),
            selection_open: false,
        }
    }

    pub(super) fn layout(&self) -> ResultLayout {
        self.layout
    }

    pub(super) fn scroll(&self) -> &ScrollHandle {
        &self.scroll
    }

    pub(super) fn width(&self) -> Rc<Cell<Pixels>> {
        Rc::clone(&self.width)
    }

    pub(super) fn scroll_to_top(&self) {
        self.scroll.set_offset(point(px(0.), px(0.)));
    }

    /// Scrolls back to the top when a new result set replaces the previous one.
    pub(super) fn restart_scroll(&self, new_results: bool) {
        if new_results {
            self.scroll_to_top();
        }
    }

    pub(super) fn columns(&self) -> usize {
        grid_columns(self.width.get())
    }
}

/// The number of grid columns that fit `width` without shrinking a card
/// below [`MIN_CARD_WIDTH`].
pub(super) fn grid_columns(width: Pixels) -> usize {
    (1..=MAX_COLUMNS)
        .rev()
        .find(|&columns| times(MIN_CARD_WIDTH, columns) + times(GRID_GAP, columns - 1) <= width)
        .unwrap_or(1)
}

impl Discover {
    pub(super) fn set_layout(&mut self, layout: ResultLayout, cx: &mut Context<'_, Self>) {
        if self.presentation.layout == layout {
            return;
        }
        let count = self.result_projects().len();
        let presentation = &mut self.presentation;
        let columns = presentation.columns();
        let offset = -presentation.scroll.offset().y;
        let first = first_visible(presentation.layout, columns, offset, count);
        presentation.layout = layout;
        let restored = offset_of(layout, columns, first);
        presentation.scroll.set_offset(point(px(0.), -restored));
        cx.notify();
    }
}

/// `length` repeated `count` times; result pages stay far below the `u16` range.
fn times(length: Pixels, count: usize) -> Pixels {
    length * f32::from(u16::try_from(count).unwrap_or(u16::MAX))
}

fn row_pitch(layout: ResultLayout) -> Pixels {
    match layout {
        ResultLayout::List => LIST_ROW_HEIGHT,
        ResultLayout::Grid => CARD_HEIGHT + GRID_GAP,
    }
}

fn per_row(layout: ResultLayout, columns: usize) -> usize {
    match layout {
        ResultLayout::List => 1,
        ResultLayout::Grid => columns.max(1),
    }
}

/// The index of the first of `count` projects at the top of the viewport.
pub(super) fn first_visible(
    layout: ResultLayout,
    columns: usize,
    offset: Pixels,
    count: usize,
) -> usize {
    let (pitch, per_row) = (row_pitch(layout), per_row(layout, columns));
    let rows = count.div_ceil(per_row);
    let rows_above = (0..rows)
        .take_while(|row| times(pitch, row + 1) <= offset)
        .count();
    rows_above.min(rows.saturating_sub(1)) * per_row
}

/// The scroll offset that brings the row holding `index` to the top.
pub(super) fn offset_of(layout: ResultLayout, columns: usize, index: usize) -> Pixels {
    times(row_pitch(layout), index / per_row(layout, columns))
}

#[cfg(test)]
#[path = "../../../../tests/frontend/app/src/discover/presentation.rs"]
mod tests;
