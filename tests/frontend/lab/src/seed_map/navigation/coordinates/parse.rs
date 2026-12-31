// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn paste_limit_counts_bytes_after_trimming_and_before_normalization() {
    let padding = " ".repeat(PASTE_LIMIT - "−1 2".len());
    assert_eq!(pasted(&format!("  −1{padding} 2  ")).unwrap().at, [-1, 2]);
    assert!(pasted(&format!("−1{padding}  2")).is_none());
}

#[test]
fn copied_positions_cover_paired_axes_debug_text_and_unknown_height() {
    for text in [
        "−14，43",
        "X: -14, Z: 43",
        "-14 65 43",
        "[-14, -60, 43]",
        "XYZ: -13.01 / 72.000 / 43.9",
        "X -14, Y 70, Z 43",
        "/tp @s -14 ~ 43",
        "tp -14 72 43",
        "/teleport @s -14 60 43 -12.1 90.00",
    ] {
        let target = Destination {
            at: [-14, 43],
            dimension: None,
        };
        assert_eq!(pasted(text), Some(target), "{text}");
        assert_eq!(fields("0", text), Some(target));
        assert_eq!(fields(text, "42"), Some(target));
    }
    assert_eq!(fields("-0.1", "+4.9").unwrap().at, [-1, 4]);
    assert_eq!(
        fields("30000000", "-30000000").unwrap().at,
        [WORLD_LIMIT, -WORLD_LIMIT]
    );
}

#[test]
fn copied_debug_commands_preserve_dimensions_and_floor_negative_axes() {
    for (name, dimension) in [
        ("overworld", Dimension::Overworld),
        ("the_nether", Dimension::Nether),
        ("the_end", Dimension::End),
    ] {
        let input =
            format!("/execute in minecraft:{name} run tp @s -0.50 80.00 -37.02 30.80 -14.10");
        assert_eq!(
            pasted(&input),
            Some(Destination {
                at: [-1, -38],
                dimension: Some(dimension)
            })
        );
    }
}

#[test]
fn malformed_relative_and_out_of_bounds_inputs_have_no_destination() {
    for value in [
        "",
        "12",
        "1,,2",
        "22 / 1 /",
        "1 2 3 4",
        "1,word,2",
        "1 NaN 2",
        "~ ~ ~",
        "30000000.1,0",
        "1 -30000001",
        "/tp @s 20 ~ ^",
        "/tp @s 3 4 5 6",
        "/tp @e 1 2 3",
        "/execute in unknown run tp @s 1 2 3",
        "/say 1 2",
        "/tp @s 1 2 3 run kill",
        "1e3 2",
        "inf 0",
    ] {
        assert!(pasted(value).is_none(), "{value}");
    }
    assert_eq!(fields("10 20", "30 40"), None);
    assert_eq!(fields("12", ""), None);
}
