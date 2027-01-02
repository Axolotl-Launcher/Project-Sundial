// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::BlockShape::{Fence, Pane, Stairs};

#[test]
fn reflected_fence_connections_and_step_corners_follow_the_template() {
    assert_eq!(Fence(0b0101).oriented(0, 90), Fence(0b1010));
    assert_eq!(Pane(0b0001).oriented(1, 90), Pane(0b1000));
    assert_eq!(Pane(0b0010).oriented(2, 270), Pane(0b0100));
    let stair = |corners| Stairs {
        corners,
        inverted: true,
    };
    assert_eq!(stair(1).oriented(1, 90), stair(4));
    assert_eq!(stair(1).oriented(2, 90), stair(1));
    let shapes = (0..=15).flat_map(|bits| [stair(bits), Fence(bits), Pane(bits)]);
    for shape in shapes {
        assert_eq!(shape.oriented(0, 90).oriented(0, 270), shape);
        for mirror in [1, 2] {
            assert_eq!(shape.oriented(mirror, 0).oriented(mirror, 0), shape);
        }
    }
}
