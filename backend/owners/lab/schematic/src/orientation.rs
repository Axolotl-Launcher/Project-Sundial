// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::{PreviewBlockState, PreviewTransform};
use PreviewTransform::{MirrorX, MirrorZ, RotateClockwise, RotateCounterClockwise};

pub(super) fn transform_state(state: &mut PreviewBlockState, transform: PreviewTransform) {
    let mirrored = matches!(transform, MirrorX | MirrorZ);
    for (key, value) in std::mem::take(&mut state.properties) {
        let next = match key.as_str() {
            "facing" | "horizontal_facing" => direction(&value, transform).to_owned(),
            "axis" | "horizontal_axis" if !mirrored && value == "x" => "z".into(),
            "axis" | "horizontal_axis" if !mirrored && value == "z" => "x".into(),
            "rotation" => rotation(value, transform),
            "shape" | "orientation" => shape(&value, transform),
            "hinge" | "type" if mirrored => handedness(&value).to_owned(),
            _ => value,
        };
        state
            .properties
            .insert(direction(&key, transform).to_owned(), next);
    }
}

fn rotation(value: String, transform: PreviewTransform) -> String {
    let Ok(n @ 0..=15) = value.parse::<u8>() else {
        return value;
    };
    let angle = match transform {
        RotateClockwise => n + 12,
        RotateCounterClockwise => n + 4,
        MirrorX => 16 - n,
        MirrorZ => 24 - n,
    };
    (angle % 16).to_string()
}

fn direction(value: &str, transform: PreviewTransform) -> &str {
    let directions = ["north", "east", "south", "west"];
    let Some(i) = directions.iter().position(|d| *d == value) else {
        return value;
    };
    let index = match transform {
        RotateClockwise => i + 3,
        RotateCounterClockwise => i + 1,
        MirrorX => 4 - i,
        MirrorZ => 6 - i,
    };
    directions[index % 4]
}

fn handedness(value: &str) -> &str {
    match value {
        "left" => "right",
        "right" => "left",
        other => other,
    }
}

fn shape(value: &str, transform: PreviewTransform) -> String {
    let Some((a, b)) = value.split_once('_') else {
        return value.to_owned();
    };
    if matches!(a, "inner" | "outer") && matches!(transform, MirrorX | MirrorZ) {
        return format!("{a}_{}", handedness(b));
    }
    let a = direction(a, transform);
    let b = direction(b, transform);
    match (a, b) {
        ("south", "north") | ("west", "east") | ("east" | "west", "south" | "north") => {
            format!("{b}_{a}")
        }
        _ => format!("{a}_{b}"),
    }
}
