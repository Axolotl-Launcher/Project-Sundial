// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! How Discover lays out results: list or grid, the retained scroll offset,
//! and the grid column count measured from the available width.

use std::{cell::Cell, rc::Rc};

use axlauncher_ui::{Pixels, ScrollAnchor, ScrollHandle, point, project_card_height, px};

/// The narrowest grid card that still fits the cover, icon and action.
const MIN_CARD_WIDTH: Pixels = px(252.);
/// Space between grid cards in both directions.
pub(super) const GRID_GAP: Pixels = px(14.);
const MAX_COLUMNS: usize = 4;
pub(super) const SEARCH_HEIGHT: Pixels = px(46.);
pub(super) const CONTROL_HEIGHT: Pixels = px(34.);
pub(super) const CONTROL_TEXT: Pixels = px(13.5);
pub(super) const CAPTION_TEXT: Pixels = px(11.5);
/// Height of one list row; rows have a fixed height so positions map to projects.
pub(super) const LIST_ROW_HEIGHT: Pixels = px(78.);
const COMPACT_ROW_HEIGHT: Pixels = px(62.);

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ResultLayout {
    List,
    Grid,
}

pub(super) struct Presentation {
    layout: ResultLayout,
    compact: bool,
    scroll: ScrollHandle,
    pub(super) project_scroll: ScrollHandle,
    pub(super) versions_anchor: ScrollAnchor,
    /// The results width from the last frame. Only a real change in the
    /// available width may reflow the grid; floating surfaces never do.
    width: Rc<Cell<Pixels>>,
    /// Whether the pending list is unfolded above the capsule.
    pub(super) selection_open: bool,
}

impl Presentation {
    pub(super) fn new(scroll: ScrollHandle) -> Self {
        let project_scroll = ScrollHandle::new();
        Self {
            layout: ResultLayout::Grid,
            compact: false,
            scroll,
            versions_anchor: ScrollAnchor::for_handle(project_scroll.clone()),
            project_scroll,
            width: Rc::new(Cell::new(Pixels::ZERO)),
            selection_open: false,
        }
    }

    pub(super) fn set_layout(&mut self, layout: ResultLayout, count: usize) {
        let columns = self.columns();
        let offset = -self.scroll.offset().y;
        let first = first_visible(self.layout, columns, offset, count, self.compact);
        self.layout = layout;
        let restored = offset_of(layout, columns, first, self.compact);
        self.scroll.set_offset(point(px(0.), -restored));
    }

    pub(super) fn compact(&self) -> bool {
        self.compact
    }

    pub(super) fn row_height(&self) -> Pixels {
        row_pitch(ResultLayout::List, self.compact)
    }

    pub(super) fn toggle_density(&mut self) {
        let offset = self.scroll.offset();
        let rows = offset.y / row_pitch(self.layout, self.compact);
        self.compact = !self.compact;
        let restored = row_pitch(self.layout, self.compact) * rows;
        self.scroll.set_offset(point(offset.x, restored));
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

/// `length` repeated `count` times; result pages stay far below the `u16` range.
fn times(length: Pixels, count: usize) -> Pixels {
    length * f32::from(u16::try_from(count).unwrap_or(u16::MAX))
}

fn row_pitch(layout: ResultLayout, compact: bool) -> Pixels {
    match layout {
        ResultLayout::List if compact => COMPACT_ROW_HEIGHT,
        ResultLayout::List => LIST_ROW_HEIGHT,
        ResultLayout::Grid => project_card_height(compact) + GRID_GAP,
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
    compact: bool,
) -> usize {
    let (pitch, per_row) = (row_pitch(layout, compact), per_row(layout, columns));
    let rows = count.div_ceil(per_row);
    let rows_above = (0..rows)
        .take_while(|row| times(pitch, row + 1) <= offset)
        .count();
    rows_above.min(rows.saturating_sub(1)) * per_row
}

/// The scroll offset that brings the row holding `index` to the top.
pub(super) fn offset_of(
    layout: ResultLayout,
    columns: usize,
    index: usize,
    compact: bool,
) -> Pixels {
    times(row_pitch(layout, compact), index / per_row(layout, columns))
}

#[cfg(test)]
#[path = "../../../../tests/frontend/app/src/discover/presentation.rs"]
mod tests;
