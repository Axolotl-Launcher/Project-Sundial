// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! The camera and visibility tests are shared with the software renderer and picking.
use super::{BACKGROUND, ChunkFaces, FOG_DEPTH, Frame, NEAR, Textures, View, alpha};
use axlauncher_render::{
    Viewport,
    voxel::{self, BlockFace, Chunk, World},
};
use std::sync::Arc;

#[derive(Default)]
pub(in crate::seed_map::underground) struct Scene {
    viewport: Viewport,
    last_size: [usize; 2],
    world: Option<World>,
}

impl Scene {
    pub fn matches(&self, size: [usize; 2]) -> bool {
        self.last_size == size
    }

    pub fn frame_size(size: [usize; 2], moving: bool) -> [usize; 2] {
        if moving && size.iter().all(|side| *side >= 16) {
            size.map(|v| v / 2)
        } else {
            size
        }
    }

    pub fn draw(
        &mut self,
        frame: Frame,
        chunks: &[Arc<ChunkFaces>],
        textures: &Textures,
    ) -> Option<Vec<u8>> {
        self.last_size = [frame.width, frame.height];
        if !Viewport::initialize_on_worker() {
            self.world = None;
            return None;
        }
        if self.world.is_none() {
            self.world = World::new(super::super::textures::SIDE as u32, textures.atlas());
        }
        let view = View::new(frame);
        let near = (frame.distance - FOG_DEPTH).max(0.);
        let camera = voxel::Camera {
            eye: view.origin,
            right: view.right,
            up: view.up,
            forward: view.forward,
            focal: view.focal,
            near: NEAR,
            fog: [near, (frame.distance - near).max(1.)],
            layers: frame.layers,
            background: BACKGROUND,
        };
        let mut visible = Vec::new();
        for chunk in chunks
            .iter()
            .filter(|chunk| view.sees(chunk.min, chunk.max))
        {
            let mesh = cached_mesh(chunk)?;
            let [x, _, z] = chunk.min;
            let distance = (f64::from(x) + 8. - frame.camera.at[0]).powi(2)
                + (f64::from(z) + 8. - frame.camera.at[2]).powi(2);
            visible.push((distance, mesh));
        }
        visible.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
        let meshes = visible
            .into_iter()
            .map(|(_, mesh)| mesh)
            .collect::<Vec<_>>();
        let size = [frame.width as u32, frame.height as u32];
        self.world
            .as_mut()?
            .draw(&mut self.viewport, size, &camera, &meshes)
    }
}

fn cached_mesh(chunk: &ChunkFaces) -> Option<&Chunk> {
    if let Some(mesh) = chunk.gpu.get() {
        return Some(mesh);
    }
    let mesh = upload(chunk)?;
    Some(chunk.gpu.get_or_init(|| mesh))
}

fn upload(chunk: &ChunkFaces) -> Option<Chunk> {
    Chunk::upload(
        chunk
            .faces
            .iter()
            .zip(&chunk.textures)
            .map(|(face, &texture)| BlockFace {
                at: face.at,
                side: face.side,
                texture,
                mask: face.layer.bit(),
                opacity: (alpha(face.layer) * 255.).round() as u8,
            }),
    )
}
