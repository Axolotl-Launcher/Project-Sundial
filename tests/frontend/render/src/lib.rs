// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn offscreen_depth_alpha_and_unaligned_rows_survive_resize() {
    if !Viewport::available() {
        eprintln!("No hardware adapter available");
        return;
    }
    let front = Quad {
        origin: [-0.5, -0.5, 1.],
        across: [1., 0., 0.],
        down: [0., 1., 0.],
        uv: [0., 0., 1., 1.],
        joint: 0,
    };
    let back = Quad {
        origin: [-0.5, -0.5, 0.],
        uv: [1., 0., 1., 1.],
        ..front
    };
    let mut model = Model::upload(&[front, back], 2, &[255, 0, 0, 255, 0, 255, 0, 255]).unwrap();
    let mut viewport = Viewport::default();
    let mut pose = [[[0.; 4]; 4]; 32];
    for (index, column) in pose[0].iter_mut().enumerate() {
        column[index] = 1.;
    }
    for width in [61, 127, 127] {
        let pixels = model.draw(&mut viewport, [width, 63], 2., &pose).unwrap();
        assert_eq!(pixels.len(), width as usize * 63 * 4);
        let samples = pixels.as_chunks::<4>().0;
        assert_eq!(samples[0], [0; 4]);
        let [blue, green, red, alpha] = samples[samples.len() / 2];
        assert_eq!([blue, green, alpha], [0, 0, 255]);
        assert!(red > 230);
        assert!(samples.iter().any(|pixel| (1..255).contains(&pixel[3])));
    }
}
