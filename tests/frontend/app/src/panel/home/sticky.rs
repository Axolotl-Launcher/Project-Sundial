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
