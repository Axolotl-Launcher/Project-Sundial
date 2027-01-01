// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::camera::*;
use axlauncher_render::structure::Face;
use serde_json::Value;
use std::collections::BTreeMap;

pub(super) const SIDES: [&str; 6] = ["east", "west", "up", "down", "south", "north"];
pub(super) fn plane(side: &str, lo: V, hi: V) -> Face {
    let [x, y, z] = lo;
    let [right, top, back] = hi;
    let [width, height, depth] = sub(hi, lo);
    let (origin, across, down) = match side {
        "east" => ([right, top, back], [0., 0., -depth], [0., -height, 0.]),
        "west" => ([x, top, z], [0., 0., depth], [0., -height, 0.]),
        "up" => ([x, top, z], [width, 0., 0.], [0., 0., depth]),
        "down" => ([x, y, back], [width, 0., 0.], [0., 0., -depth]),
        "south" => ([x, top, back], [width, 0., 0.], [0., -height, 0.]),
        _ => ([right, top, z], [-width, 0., 0.], [0., -height, 0.]),
    };
    Face {
        origin,
        across,
        down,
        warp: 0.,
        portal: 0,
        uv: [0.; 4],
        tint: [255; 4],
    }
}

fn chest_texture(id: &str) -> Option<&'static str> {
    Some(match id.strip_prefix("waxed_").unwrap_or(id) {
        "chest" => "normal",
        "trapped_chest" => "trapped",
        "ender_chest" => "ender",
        "copper_chest" => "copper",
        "exposed_copper_chest" => "copper_exposed",
        "weathered_copper_chest" => "copper_weathered",
        "oxidized_copper_chest" => "copper_oxidized",
        _ => return None,
    })
}

pub(super) fn geometry(
    id: &str,
    properties: &BTreeMap<String, String>,
    layout: &Value,
) -> Vec<Face> {
    let Some(texture) = chest_texture(id) else {
        return Vec::new();
    };
    let half = properties.get("type").map(String::as_str);
    let (suffix, x, width, lock, lock_width) = match (texture, half) {
        (_, Some("left")) if texture != "ender" => ("_left", 0., 15., 0., 1.),
        (_, Some("right")) if texture != "ender" => ("_right", 1., 15., 15., 1.),
        _ => ("", 1., 14., 7., 2.),
    };
    let rect = &layout[format!("entity/chest/{texture}{suffix}")];
    let (Some(u), Some(v)) = (rect[0].as_u64(), rect[1].as_u64()) else {
        return Vec::new();
    };
    let mut faces = Vec::with_capacity(18);
    let origin = [u as f32, v as f32];
    chest_part(&mut faces, origin, [x, 0., 1.], [width, 10., 14.], 19., 0.);
    chest_part(&mut faces, origin, [x, 10., 1.], [width, 4., 14.], 0., 1.);
    chest_part(
        &mut faces,
        origin,
        [lock, 7., 15.],
        [lock_width, 4., 1.],
        0.,
        0.,
    );
    let facing = properties
        .get("facing")
        .map(String::as_str)
        .unwrap_or("north");
    for face in &mut faces {
        face.origin = add([0.5; 3], orient(sub(face.origin, [0.5; 3]), facing));
        face.across = orient(face.across, facing);
        face.down = orient(face.down, facing);
    }
    faces
}
fn orient([x, y, z]: V, facing: &str) -> V {
    match facing {
        "east" => [z, y, -x],
        "west" => [-z, y, x],
        "north" => [-x, y, -z],
        _ => [x, y, z],
    }
}

fn chest_part(out: &mut Vec<Face>, [u, v]: [f32; 2], start: V, size: V, offset: f32, crop: f32) {
    let [width, height, depth] = size;
    let lo = mul(start, 1. / 16.);
    let hi = mul(add(start, size), 1. / 16.);
    let edge = depth + width;
    let bottom = offset + depth + height + crop;
    for side in SIDES {
        let mut face = plane(side, lo, hi);
        face.uv = match side {
            "up" => [u + edge, v + offset + depth, width, -depth],
            "down" => [u + depth, v + offset, width, depth],
            "west" => [u + depth, v + bottom, -depth, -height],
            "east" => [u + edge + depth, v + bottom, -depth, -height],
            "north" => [u + edge, v + bottom, -width, -height],
            _ => [u + 2. * edge, v + bottom, -width, -height],
        };
        out.push(face);
    }
}
