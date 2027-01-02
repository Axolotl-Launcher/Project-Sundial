// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::super::state::remember;
use super::*;

#[test]
fn accent_hex_requires_six_ascii_digits() {
    for value in ["#da2576", " DA2576 ", "#Da2576"] {
        assert_eq!(
            editor::parse_hex(value),
            Some(AccentPreferences::default().rgb)
        );
    }
    for value in [
        "#123",
        "#12345678",
        "１２３",
        "+12345",
        "g00000",
        "0x123456",
        "##123456",
        "",
    ] {
        assert_eq!(editor::parse_hex(value), None);
    }
    assert_eq!(hex([0, 10, 255]), "#000AFF");
    assert_eq!(PRESETS[0].1, Accent::default().rgb);
}

#[test]
fn accent_history_only_keeps_the_latest_six_distinct_custom_colors() {
    let mut colors = Vec::new();
    for index in 0..8 {
        remember(&mut colors, [index; 3]);
    }
    remember(&mut colors, [3; 3]);
    remember(&mut colors, PRESETS[1].1);
    assert_eq!(colors, [3, 7, 6, 5, 4, 2].map(|value| [value; 3]));
}
