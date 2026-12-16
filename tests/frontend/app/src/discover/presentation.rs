// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn the_reference_width_fits_four_columns_and_narrow_windows_keep_one() {
    // 1512 × 1050 reference: 1370 px of results between the page insets.
    assert_eq!(grid_columns(px(1370.)), 4);
    assert_eq!(grid_columns(px(1000.)), 3);
    assert_eq!(grid_columns(px(200.)), 1);
    assert_eq!(grid_columns(Pixels::ZERO), 1);
    assert_eq!(grid_columns(px(9000.)), MAX_COLUMNS);
}

#[test]
fn switching_layouts_keeps_the_first_visible_project() {
    let columns = 4;
    let offset = (CARD_HEIGHT + GRID_GAP) * 2.;
    let count = 16;
    let first = first_visible(ResultLayout::Grid, columns, offset, count);
    assert_eq!(first, 8);
    let list = offset_of(ResultLayout::List, columns, first);
    assert_eq!(list, LIST_ROW_HEIGHT * 8.);
    assert_eq!(
        first_visible(ResultLayout::List, columns, list, count),
        first
    );
    // Returning to the grid lands on the row that holds the same project.
    let grid = offset_of(ResultLayout::Grid, columns, first);
    assert_eq!(
        first_visible(ResultLayout::Grid, columns, grid, count),
        first
    );
    assert_eq!(
        first_visible(ResultLayout::List, columns, px(-40.), count),
        0
    );
    // An offset past the end lands on the last row rather than beyond the results.
    assert_eq!(
        first_visible(ResultLayout::List, columns, px(1.0e6), count),
        count - 1
    );
}
