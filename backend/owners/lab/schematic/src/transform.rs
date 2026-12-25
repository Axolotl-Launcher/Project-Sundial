// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
impl PreviewSession {
    pub(super) fn refresh_manifest(&mut self) {
        let mut material_counts = HashMap::<String, u64>::new();
        let mut block_count = 0u64;
        for region in &mut self.regions {
            region.manifest.block_count = region
                .chunks
                .values()
                .map(|chunk| chunk.non_air_blocks as u64)
                .sum();
            block_count += region.manifest.block_count;
            region.manifest.chunks = region
                .chunks
                .iter()
                .filter(|(_, chunk)| chunk.non_air_blocks > 0)
                .map(|(position, chunk)| PreviewChunkDescriptor {
                    position: *position,
                    non_air_blocks: chunk.non_air_blocks,
                })
                .collect();
            region
                .manifest
                .chunks
                .sort_by_key(|chunk| (chunk.position[1], chunk.position[2], chunk.position[0]));
            count_materials(region, &self.manifest.palette, &mut material_counts);
        }
        self.manifest.block_count = block_count;
        self.manifest.regions = self
            .regions
            .iter()
            .map(|region| region.manifest.clone())
            .collect();
        self.manifest.materials = material_counts
            .into_iter()
            .map(|(name, count)| PreviewMaterial { name, count })
            .collect();
        self.manifest.materials.sort_by(|left, right| {
            right
                .count
                .cmp(&left.count)
                .then_with(|| left.name.cmp(&right.name))
        });
    }

    pub(super) fn litematic_root(&self) -> Option<&NbtCompound> {
        match self.preserved.as_ref()? {
            PreservedSchematic::Litematic(root) => Some(root.as_ref()),
            PreservedSchematic::Sponge(_) => None,
        }
    }

    pub(super) fn litematic_region(&self, name: &str) -> Option<&NbtCompound> {
        self.litematic_root()?
            .compound("Regions")
            .ok()?
            .compound(name)
            .ok()
    }

    pub(super) fn sponge_preserved(&self) -> Option<&SpongePreserved> {
        match self.preserved.as_ref()? {
            PreservedSchematic::Sponge(preserved) => Some(preserved.as_ref()),
            PreservedSchematic::Litematic(_) => None,
        }
    }

    /// Metadata the source file carried, whichever format it came from. Both
    /// exporters seed from it so converting between formats does not drop
    /// fields the manifest does not model.
    pub(super) fn source_metadata(&self) -> Option<NbtCompound> {
        match self.preserved.as_ref()? {
            PreservedSchematic::Litematic(root) => root.compound("Metadata").ok().cloned(),
            PreservedSchematic::Sponge(preserved) => preserved.schematic_metadata().cloned(),
        }
    }

    pub(super) fn transform_preserved_data(
        &mut self,
        transform: PreviewTransform,
        sizes: &[(String, [u32; 3])],
    ) {
        let next = match self.preserved.as_ref() {
            Some(PreservedSchematic::Litematic(preserved)) => {
                let root = move_regions(preserved, sizes, transform);
                Some(PreservedSchematic::Litematic(Arc::new(root)))
            }
            Some(PreservedSchematic::Sponge(preserved)) => {
                let size = sizes.first().map(|(_, size)| *size).unwrap_or_default();
                let mut next = preserved.as_ref().clone();
                transform_entry_list(&mut next.entities, size, transform);
                transform_entry_list(&mut next.block_entities, size, transform);
                transform_sponge_biomes(&mut next.root, size, transform);
                Some(PreservedSchematic::Sponge(Arc::new(next)))
            }
            None => None,
        };
        self.preserved = next;
    }

    pub(super) fn apply_transform(&mut self, transform: PreviewTransform) -> Result<(), String> {
        let transform_min = self.manifest.min;
        let transform_max = self.manifest.max;
        let preserved_sizes = self
            .regions
            .iter()
            .map(|region| (region.manifest.name.clone(), region.manifest.size))
            .collect::<Vec<_>>();
        for state in &mut self.manifest.palette {
            orientation::transform_state(state, transform);
        }
        let mut remaining = MAX_CHUNKS;
        for region in &mut self.regions {
            let transformed = move_region(
                region,
                transform_min,
                transform_max,
                transform,
                &mut remaining,
            )?;
            *region = transformed;
        }
        (self.manifest.min, self.manifest.max, self.manifest.size) =
            builder::bounds(&self.regions)?;
        self.refresh_manifest();
        self.transform_preserved_data(transform, &preserved_sizes);
        Ok(())
    }
}

fn move_regions(
    preserved: &NbtCompound,
    sizes: &[(String, [u32; 3])],
    transform: PreviewTransform,
) -> NbtCompound {
    let mut root = preserved.clone();
    let mut regions = NbtCompound::new();
    let Ok(original) = preserved.compound("Regions") else {
        return root;
    };
    for (name, tag) in original {
        let NbtTag::Compound(region) = tag else {
            regions.put(name.as_str(), tag.clone());
            continue;
        };
        let mut region = region.clone();
        if let Some((_, size)) = sizes.iter().find(|(candidate, _)| candidate == name) {
            transform_preserved_region(&mut region, *size, transform);
        }
        regions.put(name.as_str(), region);
    }
    root.put("Regions", regions);

    root
}

fn move_region(
    region: &SessionRegion,
    transform_min: [i32; 3],
    transform_max: [i32; 3],
    transform: PreviewTransform,
    remaining: &mut usize,
) -> Result<SessionRegion, String> {
    let previous = region;
    let mut transformed = SessionRegion {
        manifest: previous.manifest.clone(),
        chunks: HashMap::new(),
    };
    for (chunk_position, chunk) in &previous.chunks {
        for (index, palette_index) in chunk
            .blocks
            .iter()
            .copied()
            .enumerate()
            .filter(|(_, v)| *v != 0)
        {
            let position = [
                chunk_position[0] * CHUNK_SIZE + (index % 16) as i32,
                chunk_position[1] * CHUNK_SIZE + (index / 256) as i32,
                chunk_position[2] * CHUNK_SIZE + ((index / 16) % 16) as i32,
            ];
            transformed.set_block(
                transform_position(position, transform_min, transform_max, transform)?,
                palette_index,
                remaining,
            )?;
        }
    }
    let corners = region_corners(previous.manifest.min, previous.manifest.max)
        .into_iter()
        .map(|position| transform_position(position, transform_min, transform_max, transform))
        .collect::<Result<Vec<_>, _>>()?;
    transformed.manifest.min = [
        corners.iter().map(|point| point[0]).min().unwrap_or(0),
        corners.iter().map(|point| point[1]).min().unwrap_or(0),
        corners.iter().map(|point| point[2]).min().unwrap_or(0),
    ];
    transformed.manifest.max = [
        corners.iter().map(|point| point[0]).max().unwrap_or(0),
        corners.iter().map(|point| point[1]).max().unwrap_or(0),
        corners.iter().map(|point| point[2]).max().unwrap_or(0),
    ];
    transformed.manifest.origin = transform_position(
        previous.manifest.origin,
        transform_min,
        transform_max,
        transform,
    )?;
    transformed.manifest.size = [
        (transformed.manifest.max[0] - transformed.manifest.min[0] + 1) as u32,
        (transformed.manifest.max[1] - transformed.manifest.min[1] + 1) as u32,
        (transformed.manifest.max[2] - transformed.manifest.min[2] + 1) as u32,
    ];

    Ok(transformed)
}

fn count_materials(
    region: &SessionRegion,
    palette: &[PreviewBlockState],
    material_counts: &mut HashMap<String, u64>,
) {
    for &index in region
        .chunks
        .values()
        .flat_map(|c| c.blocks.iter())
        .filter(|&&v| v != 0)
    {
        *material_counts
            .entry(palette[index as usize].name.clone())
            .or_default() += 1;
    }
}
