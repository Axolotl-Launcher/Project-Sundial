// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Resolve the four subpixel samples before compositing the ground shadow.
use super::Surface;
use image::{Rgba, RgbaImage};

impl Surface {
    pub fn finish(mut self) -> RgbaImage {
        if let Some(edges) = self.edges {
            resolve(&mut self.pixels, edges);
        }
        let scale = self.pixels.height() as f32 / 38.;
        shadow(&mut self.pixels, self.orbit.pitch, scale);
        self.pixels
    }
}

fn resolve(output: &mut RgbaImage, edges: super::Edges) {
    let bytes: &mut [u8] = output.as_mut();
    let pixels = bytes.as_chunks_mut::<4>().0;
    for (index, samples) in edges.pixels {
        pixels[index] = resolve_pixel(samples);
    }
}

fn resolve_pixel(samples: [super::Sample; 4]) -> [u8; 4] {
    let colors = samples.map(|sample| sample.color.0);
    let sum = |channel: usize| {
        colors
            .iter()
            .map(|color| u16::from(color[channel]))
            .sum::<u16>()
    };
    let alpha = sum(3);
    if alpha == 0 {
        return [0; 4];
    }
    let count = alpha / 255;
    let color = |i| ((sum(i) + count / 2) / count) as u8;
    [color(0), color(1), color(2), ((alpha + 2) / 4) as u8]
}

pub(in crate::panel::accounts::studio) fn shadow(pixels: &mut RgbaImage, pitch: f32, scale: f32) {
    let (sin, cos) = pitch.sin_cos();
    if sin <= 0. {
        return;
    }
    let (width, height) = pixels.dimensions();
    let center = [
        width as f32 * 0.5,
        height as f32 * 0.5 + 16.45 * scale * cos,
    ];
    let radius = 8.5 * scale;
    let minor = radius * sin;
    let columns = (center[0] - radius) as u32..width.min((center[0] + radius).ceil() as u32);
    let rows = (center[1] - minor) as u32..height.min((center[1] + minor).ceil() as u32);
    for (x, y) in rows.flat_map(|y| columns.clone().map(move |x| (x, y))) {
        if pixels.get_pixel(x, y)[3] != 0 {
            continue;
        }
        let dx = (x as f32 + 0.5 - center[0]) / radius;
        let dy = (y as f32 + 0.5 - center[1]) / minor;
        let falloff = (1. - dx * dx - dy * dy).max(0.);
        let alpha = (96. * falloff * falloff * (sin * 10.).min(1.)) as u8;
        pixels.put_pixel(x, y, Rgba([0, 0, 0, alpha]));
    }
}
