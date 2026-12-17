// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
impl SessionBuilder {
    pub(super) fn new() -> Self {
        let air = PreviewBlockState::air();
        Self {
            palette: vec![air.clone()],
            palette_lookup: HashMap::from([(air.key(), 0)]),
            material_counts: HashMap::new(),
            regions: Vec::new(),
        }
    }

    pub(super) fn palette_index(&mut self, state: PreviewBlockState) -> u32 {
        let key = state.key();
        if let Some(index) = self.palette_lookup.get(&key) {
            return *index;
        }
        let index = self.palette.len() as u32;
        self.palette.push(state);
        self.palette_lookup.insert(key, index);
        index
    }

    pub(super) fn record_material(&mut self, palette_index: u32) {
        *self.material_counts.entry(palette_index).or_default() += 1;
    }

    pub(super) fn new_region(
        &self,
        id: String,
        name: String,
        origin: [i32; 3],
        size: [u32; 3],
        min: [i32; 3],
    ) -> Result<SessionRegion, String> {
        let max = checked_region_max(min, size)?;
        Ok(SessionRegion {
            manifest: PreviewRegion {
                id,
                name,
                origin,
                size,
                min,
                max,
                block_count: 0,
                chunks: Vec::new(),
            },
            chunks: HashMap::new(),
        })
    }

    pub(super) fn finish_region(&mut self, mut region: SessionRegion) {
        region.manifest.block_count = region
            .chunks
            .values()
            .map(|chunk| chunk.non_air_blocks as u64)
            .sum();
        let mut chunks = region
            .chunks
            .iter()
            .map(|(position, chunk)| PreviewChunkDescriptor {
                position: *position,
                non_air_blocks: chunk.non_air_blocks,
            })
            .collect::<Vec<_>>();
        chunks.sort_by_key(|chunk| (chunk.position[1], chunk.position[2], chunk.position[0]));
        region.manifest.chunks = chunks;
        self.regions.push(region);
    }

    pub(super) fn finish(self, metadata: ManifestMetadata) -> Result<PreviewSession, String> {
        if self.regions.is_empty() {
            return Err("The schematic contains no regions".to_string());
        }
        let (min, max, size) = bounds(&self.regions)?;
        let block_count = self
            .regions
            .iter()
            .map(|region| region.manifest.block_count)
            .sum();
        let materials = materials(&self.palette, &self.material_counts);
        let manifest = PreviewManifest {
            file_name: metadata.file_name,
            source_path: metadata.source_path,

            format: metadata.format,
            format_version: metadata.format_version,
            data_version: metadata.data_version,
            name: metadata.name,
            description: metadata.description,
            author: metadata.author,
            created_at: metadata.created_at,
            modified_at: metadata.modified_at,
            min,
            max,
            size,
            block_count,
            entity_count: metadata.entity_count,
            block_entity_count: metadata.block_entity_count,
            palette: self.palette,
            materials,
            regions: self
                .regions
                .iter()
                .map(|region| region.manifest.clone())
                .collect(),
        };
        Ok(PreviewSession {
            manifest,
            regions: self.regions,
            preserved: None,
        })
    }
}

impl SessionRegion {
    pub(super) fn put_block(&mut self, position: [i32; 3], palette_index: u32) {
        let chunk_position = position.map(|value| value.div_euclid(CHUNK_SIZE));
        let local = position.map(|value| value.rem_euclid(CHUNK_SIZE) as usize);
        let index = local[1] * 256 + local[2] * 16 + local[0];
        let chunk = self
            .chunks
            .entry(chunk_position)
            .or_insert_with(|| PreviewChunk {
                blocks: Arc::new(vec![0; CHUNK_VOLUME]),
                non_air_blocks: 0,
            });
        if chunk.blocks[index] == 0 {
            chunk.non_air_blocks += 1;
        }
        Arc::make_mut(&mut chunk.blocks)[index] = palette_index;
    }

    pub(super) fn block_at(&self, position: [i32; 3]) -> u32 {
        let chunk_position = position.map(|value| value.div_euclid(CHUNK_SIZE));
        let local = position.map(|value| value.rem_euclid(CHUNK_SIZE) as usize);
        let index = local[1] * 256 + local[2] * 16 + local[0];
        self.chunks
            .get(&chunk_position)
            .map(|chunk| chunk.blocks[index])
            .unwrap_or(0)
    }

    pub(super) fn set_block(&mut self, position: [i32; 3], palette_index: u32) -> bool {
        let chunk_position = position.map(|value| value.div_euclid(CHUNK_SIZE));
        let local = position.map(|value| value.rem_euclid(CHUNK_SIZE) as usize);
        let index = local[1] * 256 + local[2] * 16 + local[0];
        if palette_index == 0 {
            return self.remove(chunk_position, index);
        }
        let chunk = self
            .chunks
            .entry(chunk_position)
            .or_insert_with(|| PreviewChunk {
                blocks: Arc::new(vec![0; CHUNK_VOLUME]),
                non_air_blocks: 0,
            });
        if chunk.blocks[index] == palette_index {
            return false;
        }
        if chunk.blocks[index] == 0 {
            chunk.non_air_blocks += 1;
        }
        Arc::make_mut(&mut chunk.blocks)[index] = palette_index;
        true
    }
}
pub(super) fn bounds(regions: &[SessionRegion]) -> Result<([i32; 3], [i32; 3], [u32; 3]), String> {
    let min = std::array::from_fn(|i| {
        regions
            .iter()
            .map(|r| r.manifest.min[i])
            .min()
            .unwrap_or_default()
    });
    let max = std::array::from_fn(|i| {
        regions
            .iter()
            .map(|r| r.manifest.max[i])
            .max()
            .unwrap_or_default()
    });
    let mut size = [0; 3];
    for i in 0..3 {
        size[i] = u32::try_from(i64::from(max[i]) - i64::from(min[i]) + 1)
            .map_err(|_| "Schematic span too large")?;
    }
    Ok((min, max, size))
}

fn materials(palette: &[PreviewBlockState], counts: &HashMap<u32, u64>) -> Vec<PreviewMaterial> {
    let mut materials_by_name = HashMap::<String, u64>::new();
    for (index, count) in counts {
        if let Some(state) = palette.get(*index as usize) {
            *materials_by_name.entry(state.name.clone()).or_default() += count;
        }
    }
    let mut materials = materials_by_name
        .into_iter()
        .map(|(name, count)| PreviewMaterial { name, count })
        .collect::<Vec<_>>();
    materials.sort_by(|left, right| {
        right
            .count
            .cmp(&left.count)
            .then_with(|| left.name.cmp(&right.name))
    });

    materials
}
impl SessionRegion {
    fn remove(&mut self, position: [i32; 3], index: usize) -> bool {
        let Some(chunk) = self.chunks.get_mut(&position) else {
            return false;
        };
        if chunk.blocks[index] == 0 {
            return false;
        }
        Arc::make_mut(&mut chunk.blocks)[index] = 0;
        chunk.non_air_blocks -= 1;
        if chunk.non_air_blocks == 0 {
            self.chunks.remove(&position);
        }
        true
    }
}

pub(super) fn palette_indices(
    builder: &mut SessionBuilder,
    local_palette: &[PreviewBlockState],
) -> Vec<u32> {
    local_palette
        .iter()
        .map(|state| {
            if state.is_air() {
                0
            } else {
                builder.palette_index(state.clone())
            }
        })
        .collect()
}
