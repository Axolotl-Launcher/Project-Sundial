// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Six articulated body parts share their joint transforms with the worn layers.
use super::armor::Piece;
use super::projection::{Block, Orbit, Surface};
use super::texture::Skin;
use image::RgbaImage;

#[derive(Clone, Default)]
pub(super) struct Equipment {
    pub pieces: [Piece; 4],
    layers: [Option<RgbaImage>; 4],
}

impl Equipment {
    pub fn equip(&mut self, index: usize, piece: Piece) {
        self.pieces[index] = piece;
        self.layers[index] = piece.texture(index == 2);
    }
}

pub(super) fn render(skin: &Skin, equipment: &Equipment, orbit: Orbit, time: f32) -> RgbaImage {
    let mut surface = Surface::new(orbit);
    let mut player = Player {
        skin,
        equipment,
        surface: &mut surface,
    };
    player.torso(time);
    for side in [-1., 1.] {
        player.arm(side, time);
        player.leg(side);
    }
    surface.pixels
}

struct Player<'a> {
    skin: &'a Skin,
    equipment: &'a Equipment,
    surface: &'a mut Surface,
}

impl Player<'_> {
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
        self.surface
            .draw(&head, &self.skin.pixels, [32, 0], 0.5, false);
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
        if let Some(cape) = &self.skin.cape {
            let back = Block {
                center: [0., 16., -3.6],
                size: [10., 16., 1.],
                pivot: [0., 8., -3.6],
                tilt: -0.19 - 0.035 * time.sin(),
                roll: 0.,
            };
            self.surface.draw(&back, cape, [0, 0], 0., false);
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
            self.surface
                .draw(block, &self.skin.pixels, overlay, 0.25, false);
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
