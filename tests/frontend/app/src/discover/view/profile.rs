// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::game_ranges;

#[test]
fn compatibility_combines_only_consecutive_patches_in_the_same_series() {
    let versions = [
        "26.2", "26.1.2", "26.1.1", "26.1", "1.21.5", "1.21.3", "1.21.2",
    ];
    assert_eq!(
        game_ranges(&versions.map(String::from)),
        ["26.2", "26.1–26.1.2", "1.21.5", "1.21.2–1.21.3"]
    );
    assert_eq!(game_ranges(&["26.4-rc-2".into()]), ["26.4-rc-2"]);
}

#[test]
fn snapshots_and_previews_keep_their_place_among_release_ranges() {
    let versions = [
        "26.4-rc-2",
        "26.3.2",
        "26.3.1",
        "25w14a",
        "1.21.1",
        "1.21",
        "beta.1.2",
        "beta.1.1",
    ];
    assert_eq!(
        game_ranges(&versions.map(String::from)),
        [
            "26.4-rc-2",
            "26.3.1–26.3.2",
            "25w14a",
            "1.21–1.21.1",
            "beta.1.2",
            "beta.1.1"
        ]
    );
}
