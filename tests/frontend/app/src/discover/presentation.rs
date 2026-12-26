// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn the_reference_width_fits_four_columns_and_narrow_windows_keep_one() {
    // 1512 × 1050 reference: 1370 px of results between the page insets.
    assert_eq!(grid_columns(px(1370.)), 4);
    assert_eq!(grid_columns(px(1128.)), 4);
    assert_eq!(grid_columns(px(1000.)), 3);
    assert_eq!(grid_columns(px(200.)), 1);
    assert_eq!(grid_columns(Pixels::ZERO), 1);
    assert_eq!(grid_columns(px(9000.)), MAX_COLUMNS);
}

#[test]
fn switching_layouts_keeps_the_first_visible_project() {
    let columns = 4;
    let offset = (project_card_height(false) + GRID_GAP) * 2.;
    let count = 16;
    let first = first_visible(ResultLayout::Grid, columns, offset, count, false);
    assert_eq!(first, 8);
    let list = offset_of(ResultLayout::List, columns, first, false);
    assert_eq!(list, LIST_ROW_HEIGHT * 8.);
    assert_eq!(
        first_visible(ResultLayout::List, columns, list, count, false),
        first
    );
    // Returning to the grid lands on the row that holds the same project.
    let grid = offset_of(ResultLayout::Grid, columns, first, false);
    assert_eq!(
        first_visible(ResultLayout::Grid, columns, grid, count, false),
        first
    );
    assert_eq!(
        first_visible(ResultLayout::List, columns, px(-40.), count, false),
        0
    );
    // An offset past the end lands on the last row rather than beyond the results.
    assert_eq!(
        first_visible(ResultLayout::List, columns, px(1.0e6), count, false),
        count - 1
    );
}

#[test]
fn density_preserves_the_visible_project_across_layout_changes() {
    let scroll = ScrollHandle::new();
    let mut presentation = Presentation::new(scroll.clone());
    presentation.width().set(px(1128.));
    scroll.set_offset(point(px(0.), -row_pitch(ResultLayout::Grid, false) * 2.5));
    presentation.toggle_density();
    assert!(presentation.compact());
    assert_eq!(
        scroll.offset().y,
        -row_pitch(ResultLayout::Grid, true) * 2.5
    );
    presentation.set_layout(ResultLayout::List, 16);
    assert_eq!(scroll.offset().y, -presentation.row_height() * 8.);
    let compact_height = presentation.row_height();
    presentation.toggle_density();
    assert!(presentation.row_height() > compact_height);
    assert_eq!(scroll.offset().y, -LIST_ROW_HEIGHT * 8.);
    presentation.set_layout(ResultLayout::Grid, 16);
    assert_eq!(
        scroll.offset().y,
        -row_pitch(ResultLayout::Grid, false) * 2.
    );
}
