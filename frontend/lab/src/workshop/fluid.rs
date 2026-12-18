// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Four neighbouring cells share each corner of a fluid surface.
use super::{Block, Doc, Filters, State, camera::*};
use axlauncher_render::structure::Face;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Water,
    Lava,
}
fn kind(state: &State) -> Option<Kind> {
    match state.name.as_str() {
        "minecraft:water" | "minecraft:bubble_column" => Some(Kind::Water),
        "minecraft:lava" => Some(Kind::Lava),
        _ if state
            .properties
            .get("waterlogged")
            .is_some_and(|v| v == "true") =>
        {
            Some(Kind::Water)
        }
        _ => None,
    }
}
fn height(state: &State) -> f32 {
    match state
        .properties
        .get("level")
        .and_then(|s| s.parse::<u8>().ok())
        .unwrap_or_default()
    {
        0 => 8. / 9.,
        level @ 1..=7 => f32::from(8 - level) / 9.,
        _ => 1.,
    }
}
fn fluid_weight(h: f32) -> f32 {
    if h >= 0.8 { 10. } else { 1. }
}
fn corner(doc: &Doc, (region, pos): Block, filter: &Filters, fluid: Kind, x: i32, z: i32) -> f32 {
    let mut samples = 0.;
    let mut total = 0.;
    let at = |dx: i32, dy: i32, dz: i32| {
        let p = [
            pos[0].saturating_add(dx),
            pos[1].saturating_add(dy),
            pos[2].saturating_add(dz),
        ];
        let index = if filter.visible((region, p)) {
            doc.block(region, p)
        } else {
            0
        };
        &doc.palette()[index as usize]
    };
    for (dx, dz) in [(x, z), (x - 1, z), (x, z - 1), (x - 1, z - 1)] {
        if filter.spacing == 0 && kind(at(dx, 1, dz)) == Some(fluid) {
            return 1.;
        }
        let state = at(dx, 0, dz);
        if kind(state) == Some(fluid) {
            let h = height(state);
            let weight = fluid_weight(h);
            total += h * weight;
            samples += weight;
        } else if state.name == "minecraft:air" {
            samples += 1.;
        }
    }
    if samples == 0. {
        8. / 9.
    } else {
        total / samples
    }
}
pub(super) fn geometry(
    doc: &Doc,
    block: Block,
    filter: &Filters,
    state: &State,
    faces: &[Face],
) -> Option<Vec<Face>> {
    let fluid = kind(state)?;
    let mut out = faces.to_vec();
    let count = out.len();
    let heights: [f32; 4] =
        std::array::from_fn(|i| corner(doc, block, filter, fluid, (i % 2) as i32, (i / 2) as i32));
    let adjust = |mut p: V| {
        if p[1] > 0.5 {
            p[1] = heights[usize::from(p[0] > 0.5) + 2 * usize::from(p[2] > 0.5)];
        }
        p
    };
    for face in out.iter_mut().skip(count.saturating_sub(6)) {
        let origin = adjust(face.origin);
        let across = sub(adjust(add(face.origin, face.across)), origin);
        let down = sub(adjust(add(face.origin, face.down)), origin);
        let end = adjust(add(add(face.origin, face.across), face.down));
        face.warp = end[1] - origin[1] - across[1] - down[1];
        face.origin = origin;
        face.across = across;
        face.down = down;
    }
    if state.name == "minecraft:bubble_column" && filter.translucent {
        bubbles(block.1, &mut out);
    }
    Some(out)
}
fn bubbles([x, y, z]: [i32; 3], out: &mut Vec<Face>) {
    let seed = (x as u64).rotate_left(23) ^ (y as u64).rotate_left(43) ^ z as u64;
    let mut rng = fastrand::Rng::with_seed(seed);
    for _ in 0..5 {
        let radius = 0.1 + rng.f32() * 0.06;
        let center = [
            radius + rng.f32() * (1. - 2. * radius),
            radius + rng.f32() * (0.85 - 2. * radius),
            radius + rng.f32() * (1. - 2. * radius),
        ];
        let yaw = rng.f32() * std::f32::consts::PI;
        for i in 0..4 {
            let (sin, cos) = (yaw + i as f32 * std::f32::consts::FRAC_PI_2).sin_cos();
            let across = mul([cos, 0., sin], radius * 2.);
            let down = [0., -radius * 2., 0.];
            out.push(Face {
                origin: sub(center, mul(add(across, down), 0.5)),
                across,
                down,
                uv: [0., 2128., 8., 8.],
                tint: [255, 255, 255, 254],
                warp: 0.,
                portal: 0,
            });
        }
    }
}
