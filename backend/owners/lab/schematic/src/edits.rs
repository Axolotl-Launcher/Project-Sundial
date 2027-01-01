// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use std::collections::HashSet;

type ChangedBlocks = HashMap<String, HashSet<[i32; 3]>>;
impl PreviewSession {
    pub(super) fn apply_session_edits(
        &mut self,
        edits: Vec<PreviewBlockEdit>,
        target_state: Option<PreviewBlockState>,
        mode: EditMode,
    ) -> Result<(), String> {
        let target_state = target_state.map(|mut state| {
            state.name = normalize_block_name(&state.name);
            state
        });
        let mut remaining = MAX_CHUNKS - self.regions.iter().map(|r| r.chunks.len()).sum::<usize>();
        let mut changed = ChangedBlocks::new();
        let mut replacements = HashMap::new();
        for edit in edits {
            let region = self
                .regions
                .iter_mut()
                .find(|region| region.manifest.id == edit.region_id)
                .ok_or_else(|| "Unknown schematic region".to_string())?;
            validate_position(edit.position, region.manifest.min, region.manifest.max)?;
            let index = region.block_at(edit.position);
            let palette_index = match replacements.entry((index, edit.palette_index)) {
                std::collections::hash_map::Entry::Occupied(v) => *v.get(),
                std::collections::hash_map::Entry::Vacant(v) => *v.insert(resolve(
                    &mut self.manifest.palette,
                    index,
                    edit.palette_index,
                    target_state.as_ref(),
                    &mode,
                )?),
            };
            record_change(
                &mut changed,
                region,
                &self.manifest.palette,
                index,
                palette_index,
                edit.position,
            );
            region.set_block(edit.position, palette_index, &mut remaining)?;
        }
        self.clear_block_data(&changed);
        self.refresh_manifest();
        Ok(())
    }
}
impl PreviewSession {
    fn clear_block_data(&mut self, changed: &ChangedBlocks) {
        let Some(positions) = changed.values().next() else {
            return;
        };
        let removed = match self.preserved.as_mut() {
            Some(PreservedSchematic::Litematic(root)) => {
                prune_litematic(Arc::make_mut(root), changed)
            }
            Some(PreservedSchematic::Sponge(data)) => {
                prune(&mut Arc::make_mut(data).block_entities, positions)
            }
            None => return,
        };
        self.manifest.block_entity_count -= removed as u64;
    }
}

fn record_change(
    changed: &mut ChangedBlocks,
    region: &SessionRegion,
    palette: &[PreviewBlockState],
    before: u32,
    after: u32,
    position: [i32; 3],
) {
    if palette[before as usize].name == palette[after as usize].name {
        return;
    }
    let local = std::array::from_fn(|i| position[i] - region.manifest.min[i]);
    changed
        .entry(region.manifest.name.clone())
        .or_default()
        .insert(local);
}

fn prune_litematic(root: &mut NbtCompound, changed: &ChangedBlocks) -> usize {
    let Ok(regions) = root.compound_mut("Regions") else {
        return 0;
    };
    let mut removed = 0;
    for (name, positions) in changed {
        if let Ok(region) = regions.compound_mut(name) {
            removed += prune_region(region, positions);
        }
    }
    removed
}

fn prune_region(region: &mut NbtCompound, positions: &HashSet<[i32; 3]>) -> usize {
    for key in ["PendingBlockTicks", "PendingFluidTicks"] {
        if let Ok(entries) = region.list_mut(key) {
            prune(entries, positions);
        }
    }
    region
        .list_mut("TileEntities")
        .map_or(0, |list| prune(list, positions))
}

fn prune(entries: &mut NbtList, positions: &HashSet<[i32; 3]>) -> usize {
    let before = entries.len();
    entries.retain(|entry| {
        let NbtTag::Compound(tag) = entry else {
            return true;
        };
        preserved_entry_position(tag).is_none_or(|pos| !positions.contains(&position_as_block(pos)))
    });
    before - entries.len()
}

fn resolve(
    palette: &mut Vec<PreviewBlockState>,
    source: u32,
    requested: u32,
    target: Option<&PreviewBlockState>,
    mode: &EditMode,
) -> Result<u32, String> {
    let Some(target) = target else {
        let state = palette
            .get(requested as usize)
            .ok_or("Unknown palette entry")?;
        return Ok(if state.is_air() { 0 } else { requested });
    };
    let mut state = replacement_state(
        &palette[source as usize],
        target,
        matches!(mode, EditMode::Patch),
    );
    if let EditMode::Replace { overrides } = mode {
        state.properties.extend(overrides.clone());
    }
    if state.is_air() {
        return Ok(0);
    }
    if let Some(index) = palette
        .iter()
        .position(|s| s.name == state.name && s.properties == state.properties)
    {
        return Ok(index as u32);
    }
    validate_palette_size(palette.len() + 1)?;
    let index = palette.len() as u32;
    palette.push(state);
    Ok(index)
}

fn validate_position(position: [i32; 3], min: [i32; 3], max: [i32; 3]) -> Result<(), String> {
    if position
        .iter()
        .enumerate()
        .any(|(axis, value)| !(min[axis]..=max[axis]).contains(value))
    {
        return Err("Block edit is outside its schematic region".into());
    }
    Ok(())
}
