// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

pub(super) fn materials(
    palette: &[PreviewBlockState],
    counts: &HashMap<u32, u64>,
) -> Vec<PreviewMaterial> {
    let mut materials_by_name = HashMap::<&str, u64>::new();
    for (index, count) in counts {
        if let Some(state) = palette.get(*index as usize)
            && !state.is_air()
        {
            *materials_by_name.entry(&state.name).or_default() += count;
        }
    }
    let mut materials = materials_by_name
        .into_iter()
        .map(|(name, count)| PreviewMaterial {
            name: name.to_owned(),
            count,
        })
        .collect::<Vec<_>>();
    materials.sort_by(|left, right| {
        right
            .count
            .cmp(&left.count)
            .then_with(|| left.name.cmp(&right.name))
    });

    materials
}

pub(super) fn count_materials(region: &SessionRegion, material_counts: &mut HashMap<u32, u64>) {
    for &index in region
        .chunks
        .values()
        .flat_map(|c| c.blocks.iter())
        .filter(|&&v| v != 0)
    {
        *material_counts.entry(index).or_default() += 1;
    }
}
