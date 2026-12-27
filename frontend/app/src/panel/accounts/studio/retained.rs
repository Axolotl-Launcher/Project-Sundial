// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Record atlas faces once and replay only the joint transforms on animated frames.
use super::projection::{Block, Orbit, Painter, Point, shadow, transform};
use super::{
    model::{self, Equipment},
    texture::Skin,
};
use axlauncher_render::{MAX_JOINTS, Model, Pose, Quad, Viewport};
use axlauncher_ui::RenderImage;
use image::{Frame, RgbaImage};
use std::sync::Arc;

#[derive(Default)]
pub(super) struct Preview {
    viewport: Viewport,
    mesh: Option<Mesh>,
    fallback: Option<&'static str>,
}

struct Mesh {
    skin: Arc<Skin>,
    equipment: Arc<Equipment>,
    model: Model,
}

impl Preview {
    pub fn frame(
        mut self,
        skin: Arc<Skin>,
        equipment: Arc<Equipment>,
        orbit: Orbit,
        time: f32,
    ) -> (Self, Arc<RenderImage>) {
        let result = self.draw(&skin, &equipment, orbit, time);
        if let Err(stage) = &result
            && self.fallback != Some(*stage)
        {
            tracing::debug!(stage, "Using software player preview");
        }
        self.fallback = result.as_ref().err().copied();
        let image = match result {
            Ok(pixels) => Arc::new(RenderImage::new(vec![Frame::new(pixels)])),
            Err(_) => super::texture::display(model::render(&skin, &equipment, orbit, time)),
        };
        (self, image)
    }

    pub fn draw(
        &mut self,
        skin: &Arc<Skin>,
        equipment: &Arc<Equipment>,
        orbit: Orbit,
        time: f32,
    ) -> Result<RgbaImage, &'static str> {
        if !Viewport::initialize_on_worker() {
            return Err("device initialization");
        }
        let rebuild = self.mesh.as_ref().is_none_or(|mesh| {
            !Arc::ptr_eq(&mesh.skin, skin) || !Arc::ptr_eq(&mesh.equipment, equipment)
        });
        let mut frame = Capture {
            orbit,
            pose: [[[0.; 4]; 4]; MAX_JOINTS],
            joints: 0,
            geometry: rebuild.then(Geometry::default),
        };
        model::paint(&mut frame, skin, equipment, time);
        if frame.joints > frame.pose.len() {
            return Err("joint capacity");
        }
        if let Some(geometry) = frame.geometry {
            self.mesh = Some(Mesh {
                skin: skin.clone(),
                equipment: equipment.clone(),
                model: geometry.upload().ok_or("mesh upload")?,
            });
        }
        let model = &mut self.mesh.as_mut().ok_or("mesh lookup")?.model;
        let pixels = model
            .draw(&mut self.viewport, [384, 512], 38., &frame.pose)
            .ok_or("draw or readback")?;
        // GPUI RenderImage stores BGRA bytes in the image crate's four-channel frame.
        let mut image = RgbaImage::from_raw(384, 512, pixels).ok_or("image conversion")?;
        shadow(&mut image, orbit.pitch, 512. / 38.);
        Ok(image)
    }
}

#[derive(Default)]
struct Geometry {
    faces: Vec<Quad>,
    atlas: Vec<u8>,
    offsets: Vec<(*const u8, u32)>,
}

impl Geometry {
    fn push(
        &mut self,
        joint: u32,
        texture: &RgbaImage,
        [origin, right, bottom]: [Point; 3],
        [u, v, width, height]: [u32; 4],
        mirror: bool,
        flip_v: bool,
    ) {
        let row = self.row(texture);
        let (start, span) = if mirror {
            ((u + width) as f32, -(width as f32))
        } else {
            (u as f32, width as f32)
        };
        let (v_start, v_span) = if flip_v {
            ((v + height + row) as f32, -(height as f32))
        } else {
            ((v + row) as f32, height as f32)
        };
        self.faces.push(Quad {
            origin,
            across: difference(right, origin),
            down: difference(bottom, origin),
            uv: [start, v_start, span, v_span],
            joint,
        });
    }

    fn upload(self) -> Option<Model> {
        Model::upload(&self.faces, 64, &self.atlas)
    }

    fn row(&mut self, texture: &RgbaImage) -> u32 {
        let key = texture.as_ptr();
        if let Some((_, row)) = self.offsets.iter().find(|(address, _)| *address == key) {
            return *row;
        }
        let row = (self.atlas.len() / (64 * 4)) as u32;
        self.offsets.push((key, row));
        self.atlas.extend_from_slice(texture.as_raw());
        row
    }
}

struct Capture {
    orbit: Orbit,
    pose: Pose,
    joints: usize,
    geometry: Option<Geometry>,
}

impl Painter for Capture {
    fn begin(&mut self, block: &Block) -> bool {
        self.joints += 1;
        let Some(matrix) = self.pose.get_mut(self.joints - 1) else {
            return false;
        };
        let origin = transform(block, [0.; 3], self.orbit);
        for (axis, column) in matrix[..3].iter_mut().enumerate() {
            let mut unit = [0.; 3];
            unit[axis] = 1.;
            let point = transform(block, unit, self.orbit);
            column[..3].copy_from_slice(&difference(point, origin));
        }
        matrix[3] = [origin[0], origin[1], origin[2], 1.];
        self.geometry.is_some()
    }

    fn project(&self, _block: &Block, position: Point) -> Point {
        position
    }

    fn face(
        &mut self,
        texture: &RgbaImage,
        points: [Point; 3],
        rect: [u32; 4],
        mirror: bool,
        flip_v: bool,
    ) {
        let Some(geometry) = &mut self.geometry else {
            return;
        };
        geometry.push(
            (self.joints - 1) as u32,
            texture,
            points,
            rect,
            mirror,
            flip_v,
        );
    }
}

fn difference(point: Point, origin: Point) -> Point {
    std::array::from_fn(|axis| point[axis] - origin[axis])
}
