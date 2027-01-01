// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::camera::*;
use axlauncher_render::structure::{Face, View};
use image::RgbaImage;

pub(super) fn sample(atlas: &RgbaImage, face: Face, u: f32, v: f32) -> Option<[u8; 4]> {
    if face.uv[0] < 0. {
        return Some(face.tint);
    }
    let texel = |start: f32, span: f32, fraction: f32| {
        let end = start + span;
        let first = start.min(end).floor();
        let last = (start.max(end).ceil() - 1.).max(first);
        (start + fraction * span).clamp(first, last) as u32
    };
    let pixel = atlas.get_pixel_checked(
        texel(face.uv[0], face.uv[2], u),
        texel(face.uv[1], face.uv[3], v),
    )?;
    if pixel[3] < 26 {
        return None;
    }
    let channel = |i: usize| (u16::from(pixel[i]) * u16::from(face.tint[i]) / 255) as u8;
    Some([channel(0), channel(1), channel(2), face.tint[3]])
}

pub(super) fn render<'a>(
    [width, height]: [u32; 2],
    view: View,
    faces: impl Iterator<Item = &'a Face>,
    atlas: &RgbaImage,
) -> Vec<u8> {
    let mut depth = vec![f32::INFINITY; (width * height) as usize];
    let mut frame = vec![0; depth.len() * 4];
    for &face in faces {
        draw_face([width, height], view, face, atlas, &mut depth, &mut frame);
    }
    frame
}
fn composite(pixel: &mut [u8], color: [u8; 4]) {
    let a = u16::from(color[3]);
    for i in 0..4 {
        let c = if i == 3 { 255 } else { u16::from(color[i]) };
        pixel[i] = ((c * a + u16::from(pixel[i]) * (255 - a)) / 255) as u8;
    }
}

fn draw_face(
    [width, height]: [u32; 2],
    view: View,
    face: Face,
    atlas: &RgbaImage,
    depth: &mut [f32],
    frame: &mut [u8],
) {
    let viewport_width = width as f32;
    let viewport_height = height as f32;
    let mut min = [viewport_width, viewport_height];
    let mut max = [0_f32; 2];
    for corner in [
        [0.; 3],
        face.across,
        face.down,
        add(add(face.across, face.down), [0., face.warp, 0.]),
    ] {
        let Some([x, y]) = project(view, add(face.origin, corner)) else {
            continue;
        };
        let x = (x + 1.) * viewport_width / 2.;
        let y = (1. - y) * viewport_height / 2.;
        min = [min[0].min(x), min[1].min(y)];
        max = [max[0].max(x), max[1].max(y)];
    }
    let rows = min[1] as u32..height.min(max[1].ceil() as u32);
    let columns = min[0] as u32..width.min(max[0].ceil() as u32);
    for (x, y) in rows.flat_map(|y| columns.clone().map(move |x| (x, y))) {
        let (eye, dir) = ray(
            view,
            [
                (x as f32 + 0.5) * 2. / viewport_width - 1.,
                1. - (y as f32 + 0.5) * 2. / viewport_height,
            ],
        );
        let Some((distance, u, v)) = hit(face, eye, dir) else {
            continue;
        };
        let index = (y * width + x) as usize;
        if distance >= depth[index] {
            continue;
        }
        let color = if face.portal != 0 {
            portal_color(atlas, face, view, x, y)
        } else {
            sample(atlas, face, u, v)
        };
        let Some([red, green, blue, alpha]) = color else {
            continue;
        };
        if alpha == 255 {
            depth[index] = distance;
        }
        composite(
            &mut frame[index * 4..index * 4 + 4],
            [blue, green, red, alpha],
        );
    }
}

fn portal_color(atlas: &RgbaImage, face: Face, view: View, x: u32, y: u32) -> Option<[u8; 4]> {
    let [atlas_x, atlas_y, width, height] = face.uv;
    let mut layer_x = (x as f32 + 0.5) / width + view.forward[0] * 0.25;
    let mut layer_y = (y as f32 + 0.5) / height + view.forward[1] * 0.25;
    let mut color = [0.012, 0.022, 0.055];
    for i in 0..5 {
        let tx = atlas_x + (layer_x - layer_x.floor()) * width;
        let ty = atlas_y + (layer_y - layer_y.floor()) * height;
        let star = f32::from(atlas.get_pixel_checked(tx as u32, ty as u32)?[0]) / 255.;
        let layer = i as f32 * 0.25;
        color = add(
            color,
            mul(
                add([0.19, 0.88, 0.78], mul([0.06, -0.69, -0.26], layer)),
                star,
            ),
        );
        (layer_x, layer_y) = (
            (layer_x - layer_y) * 0.81 + 0.37,
            (layer_x + layer_y) * 0.81 + 0.21,
        );
    }
    let highlight = mul([0.03, 0.32, 0.46], 255. - f32::from(face.tint[0]));
    let channel = |i: usize| (color[i] * f32::from(face.tint[i]) + highlight[i]) as u8;
    Some([channel(0), channel(1), channel(2), 255])
}
