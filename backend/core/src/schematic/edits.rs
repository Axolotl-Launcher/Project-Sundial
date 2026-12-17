// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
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
            region.set_block(edit.position, palette_index);
        }
        self.refresh_manifest();
        Ok(())
    }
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
