// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
pub(super) fn region_corners(min: [i32; 3], max: [i32; 3]) -> [[i32; 3]; 8] {
    [
        [min[0], min[1], min[2]],
        [min[0], min[1], max[2]],
        [min[0], max[1], min[2]],
        [min[0], max[1], max[2]],
        [max[0], min[1], min[2]],
        [max[0], min[1], max[2]],
        [max[0], max[1], min[2]],
        [max[0], max[1], max[2]],
    ]
}

pub(super) fn transform_position(
    position: [i32; 3],
    min: [i32; 3],
    max: [i32; 3],
    transform: PreviewTransform,
) -> Result<[i32; 3], String> {
    let x = position[0] as i64;
    let z = position[2] as i64;
    let min_x = min[0] as i64;
    let min_z = min[2] as i64;
    let max_x = max[0] as i64;
    let max_z = max[2] as i64;
    let (new_x, new_z) = match transform {
        PreviewTransform::RotateClockwise => (min_x + z - min_z, min_z + max_x - x),
        PreviewTransform::RotateCounterClockwise => (min_x + max_z - z, min_z + x - min_x),
        PreviewTransform::MirrorX => (min_x + max_x - x, z),
        PreviewTransform::MirrorZ => (x, min_z + max_z - z),
    };
    Ok([
        new_x
            .try_into()
            .map_err(|_| "Transformed X coordinate is out of range")?,
        position[1],
        new_z
            .try_into()
            .map_err(|_| "Transformed Z coordinate is out of range")?,
    ])
}

/// Litematic stores block entities, entities and scheduled ticks in the same
/// region-local space as the block array, so a transform permutes their
/// coordinates exactly like the block indices.
pub(super) fn transform_local_position(
    position: [i32; 3],
    size: [u32; 3],
    transform: PreviewTransform,
) -> [i32; 3] {
    let width = size[0] as i32;
    let depth = size[2] as i32;
    match transform {
        PreviewTransform::RotateClockwise => [position[2], position[1], width - 1 - position[0]],
        PreviewTransform::RotateCounterClockwise => {
            [depth - 1 - position[2], position[1], position[0]]
        }
        PreviewTransform::MirrorX => [width - 1 - position[0], position[1], position[2]],
        PreviewTransform::MirrorZ => [position[0], position[1], depth - 1 - position[2]],
    }
}

pub(super) fn transform_local_point(
    point: [f64; 3],
    size: [u32; 3],
    transform: PreviewTransform,
) -> [f64; 3] {
    let cell = point.map(|value| value.floor() as i32);
    let fraction = [
        point[0] - f64::from(cell[0]),
        point[1] - f64::from(cell[1]),
        point[2] - f64::from(cell[2]),
    ];
    let moved = transform_local_position(cell, size, transform);
    // A transform that reverses an axis also reverses the offset inside the
    // cell, so the fraction is complemented on every reversed axis. Rotating
    // clockwise maps X onto Z and therefore reverses X; counter clockwise
    // reverses Z.
    let fraction = match transform {
        PreviewTransform::RotateClockwise => [fraction[2], fraction[1], 1.0 - fraction[0]],
        PreviewTransform::RotateCounterClockwise => [1.0 - fraction[2], fraction[1], fraction[0]],
        PreviewTransform::MirrorX => [1.0 - fraction[0], fraction[1], fraction[2]],
        PreviewTransform::MirrorZ => [fraction[0], fraction[1], 1.0 - fraction[2]],
    };
    [
        f64::from(moved[0]) + fraction[0],
        f64::from(moved[1]) + fraction[1],
        f64::from(moved[2]) + fraction[2],
    ]
}
