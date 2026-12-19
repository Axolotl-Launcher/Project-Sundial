// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Six articulated body parts share their joint transforms with the worn layers.
use super::armor::Piece;
use super::projection::{Block, Orbit, Painter, Surface, draw_overlay};
use super::texture::{self, Skin};
use axlauncher_ui::RenderImage;
use image::RgbaImage;
use std::sync::{Arc, LazyLock};

#[derive(Clone, Default)]
pub(super) struct Equipment {
    pub elytra: bool,
    pub cape: Cape,
    pub pieces: [Piece; 4],
    layers: [Option<RgbaImage>; 4],
}

#[derive(Clone, Default)]
pub(super) enum Cape {
    #[default]
    Profile,
    Hidden,
    Worn(Arc<RgbaImage>),
}

impl Equipment {
    pub fn clear(&mut self) {
        *self = Self {
            cape: self.cape.clone(),
            ..Self::default()
        };
    }

    pub fn equip(&mut self, index: usize, piece: Piece) {
        self.pieces[index] = piece;
        self.layers[index] = piece.texture(index == 2);
    }
}

pub(super) fn preset_thumbnails(slim: bool) -> &'static [Arc<RenderImage>] {
    static CLASSIC: LazyLock<Vec<Arc<RenderImage>>> = LazyLock::new(|| render_presets(false));
    static SLIM: LazyLock<Vec<Arc<RenderImage>>> = LazyLock::new(|| render_presets(true));
    if slim { &SLIM } else { &CLASSIC }
}

fn render_presets(slim: bool) -> Vec<Arc<RenderImage>> {
    texture::presets(slim).iter().map(thumbnail).collect()
}

pub(super) fn thumbnail(skin: &Skin) -> Arc<RenderImage> {
    let mut surface = Surface::new(
        Orbit {
            yaw: -30_f32.to_radians(),
            pitch: 14_f32.to_radians(),
        },
        256,
    );
    paint(&mut surface, skin, &Equipment::default(), 0.);
    let image = surface.finish();
    super::texture::display(image::imageops::crop_imm(&image, 32, 10, 128, 128).to_image())
}

pub(super) fn render(skin: &Skin, equipment: &Equipment, orbit: Orbit, time: f32) -> RgbaImage {
    let mut surface = Surface::supersampled(orbit);
    paint(&mut surface, skin, equipment, time);
    surface.finish()
}

pub(super) fn paint(surface: &mut impl Painter, skin: &Skin, equipment: &Equipment, time: f32) {
    let mut player = Player {
        skin,
        equipment,
        surface,
    };
    player.torso(time);
    for side in [-1., 1.] {
        player.arm(side, time);
        player.leg(side);
    }
}

struct Player<'a, T> {
    skin: &'a Skin,
    equipment: &'a Equipment,
    surface: &'a mut T,
}

impl<T: Painter> Player<'_, T> {
    fn torso(&mut self, time: f32) {
        let head = Block {
            center: [0., 4., 0.],
            size: [8., 8., 8.],
            pivot: [0., 8., 0.],
            tilt: 0.045 * (time * 0.73).sin(),
            roll: 0.035 * (time * 0.55).sin(),
        };
        self.surface
            .draw(&head, &self.skin.pixels, [0, 0], 0., false);
        draw_overlay(self.surface, &head, &self.skin.pixels, [32, 0]);
        self.armor(&head, 0, [0, 0], false);
        let body = Block {
            center: [0., 14., 0.],
            size: [8., 12., 4.],
            pivot: [0.; 3],
            tilt: 0.,
            roll: 0.,
        };
        self.body_part(&body, [16, 16], [16, 32], false);
        self.armor(&body, 2, [16, 16], false);
        self.armor(&body, 1, [16, 16], false);
        self.back(time);
    }

    fn back(&mut self, time: f32) {
        let cape = match &self.equipment.cape {
            Cape::Profile => self.skin.cape.as_ref(),
            Cape::Hidden => None,
            Cape::Worn(image) => Some(image.as_ref()),
        };
        if self.equipment.elytra {
            self.wings(cape, time);
        } else if let Some(cape) = cape {
            let back = Block {
                center: [0., 16., -3.6],
                size: [10., 16., 1.],
                pivot: [0., 8., -3.6],
                tilt: -0.19 - 0.035 * time.sin(),
                roll: 0.,
            };
            self.surface.draw_cape(&back, cape);
        }
    }

    fn wings(&mut self, cape: Option<&RgbaImage>, time: f32) {
        let texture = cape
            .filter(|image| has_wings(image))
            .unwrap_or(&DEFAULT_WINGS);
        let back = if self.equipment.layers[1].is_some() {
            -4.3
        } else {
            -3.3
        };
        for side in [-1., 1.] {
            let wing = folded_wing(side, back, time);
            self.surface.draw_wing(&wing, texture, side < 0.);
        }
    }

    fn arm(&mut self, side: f32, time: f32) {
        let width = if self.skin.slim { 3. } else { 4. };
        let mut arm = Block {
            center: [side * (4. + width / 2.), 14., 0.],
            size: [width, 12., 4.],
            pivot: [side * 5., 10., 0.],
            tilt: side * (0.085 + 0.065 * (time * 1.25).sin()),
            roll: -side * (0.105 + 0.038 * (time * 1.6).sin()),
        };
        if side > 0. && self.skin.pixels.height() == 64 {
            self.body_part(&arm, [32, 48], [48, 48], false);
        } else {
            self.body_part(&arm, [40, 16], [40, 32], side > 0.);
        }
        arm.size[0] = 4.;
        arm.center[0] = side * 6.;
        self.armor(&arm, 1, [40, 16], side > 0.);
    }

    fn leg(&mut self, side: f32) {
        let leg = Block {
            center: [side * 2., 26., 0.],
            size: [4., 12., 4.],
            pivot: [side * 2., 20., 0.],
            tilt: -side * 0.06,
            roll: -side * 0.025,
        };
        if side > 0. && self.skin.pixels.height() == 64 {
            self.body_part(&leg, [16, 48], [0, 48], false);
        } else {
            self.body_part(&leg, [0, 16], [0, 32], side > 0.);
        }
        self.armor(&leg, 2, [0, 16], side > 0.);
        self.armor(&leg, 3, [0, 16], side > 0.);
    }

    fn body_part(&mut self, block: &Block, base: [u32; 2], overlay: [u32; 2], mirror: bool) {
        self.surface
            .draw(block, &self.skin.pixels, base, 0., mirror);
        if self.skin.pixels.height() == 64 {
            draw_overlay(self.surface, block, &self.skin.pixels, overlay);
        }
    }

    fn armor(&mut self, block: &Block, index: usize, uv: [u32; 2], mirror: bool) {
        let Some(image) = &self.equipment.layers[index] else {
            return;
        };
        let mut inflate = if index == 2 { 0.5 } else { 1. };
        if uv == [0, 16] {
            inflate -= 0.1;
        }
        self.surface.draw(block, image, uv, inflate, mirror);
    }
}

fn folded_wing(side: f32, back: f32, time: f32) -> Block {
    Block {
        center: [side * 1.1, 18.5, back],
        size: [10., 20., 2.],
        pivot: [side * 4.5, 8.5, back],
        tilt: -0.262 - 0.012 * time.sin(),
        roll: -side * 0.262,
    }
}

fn has_wings(image: &RgbaImage) -> bool {
    (2..22).any(|y| (36..46).any(|x| image.get_pixel(x, y)[3] >= 26))
}

static DEFAULT_WINGS: LazyLock<RgbaImage> = LazyLock::new(default_wings);

fn default_wings() -> RgbaImage {
    let mut atlas = RgbaImage::new(64, 32);
    for y in 0..20 {
        for x in 0..10 {
            let color = feather(x, y);
            atlas.put_pixel(24 + x, y + 2, color);
            atlas.put_pixel(45 - x, y + 2, color);
        }
        for (x, edge) in [(22, 0), (23, 0), (34, 9), (35, 9)] {
            atlas.put_pixel(x, y + 2, feather(edge, y));
        }
    }
    for x in 0..10 {
        for y in 0..2 {
            atlas.put_pixel(24 + x, y, feather(x, 0));
            atlas.put_pixel(34 + x, y, feather(x, 19));
        }
    }
    atlas
}

fn feather(x: u32, y: u32) -> image::Rgba<u8> {
    let edge = 19 - (9 - x).pow(2) / 12;
    let shade = match (x, y) {
        _ if y > edge => return image::Rgba([0; 4]),
        (0 | 9, _) | (_, 0) => 61,
        _ if y == edge => 61,
        (1..=2, _) | (_, 1) => 125,
        _ => 94 - 3 * (x % 3) as u8,
    };
    image::Rgba([shade, shade + 3, shade + 16, 255])
}
