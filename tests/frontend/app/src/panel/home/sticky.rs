// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn the_bar_stays_hidden_until_the_first_section_is_mostly_gone() {
    assert_eq!(reveal(0.), 0.);
    assert_eq!(reveal(REVEAL_START), 0.);
    assert_eq!(reveal(1.), 1.);
    let middle = reveal((1. + REVEAL_START) / 2.);
    assert!(middle > 0. && middle < 1.);
}

#[test]
fn cover_never_shines_through_more_than_the_settled_gradient() {
    let edge = 0.94;
    for mask in [edge, 0.75, 0.56] {
        let mut previous = 0.;
        for step in 0..=100 {
            let shown = step as f32 / 100.;
            let visible = cover_opacity(shown, edge) * (1. - shown * mask);
            assert!(visible >= previous && visible <= 1. - mask);
            previous = visible;
        }
        assert!((previous - (1. - mask)).abs() <= f32::EPSILON);
    }
}
