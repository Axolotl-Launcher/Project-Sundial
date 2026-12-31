// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_core::desktop::seed_map::Part;

fn ceiling(part: &Part) -> Option<i32> {
    if part.name == "bastion/treasure/big_air_full" {
        return Some(part.min[1] + (part.max[1] - part.min[1]) / 4);
    }
    let (group, name) = part.name.strip_prefix("trial_chambers/")?.split_once('/')?;
    let height = part.max[1] - part.min[1] + 1;
    if name.contains('/') || height < 5 {
        return None;
    }
    let roof = match group {
        "chamber" => height / 4,
        "intersection" => (2 * height + 2) / 3,
        "corridor" if name.starts_with("entrance_") => height * 9 / 20,
        "corridor" => (height + 1) / 3,
        "hallway" => (height / 4).max(2),
        _ => return None,
    };
    Some(part.max[1] - roof)
}

fn roof_cut(part: &Part) -> i32 {
    if part.name == "monument/building" {
        part.min[1]
    } else if part.name.starts_with("woodland_mansion/roof") {
        part.min[1] - 1
    } else {
        i32::MAX
    }
}

pub(super) fn ceilings(parts: &[Part]) -> Vec<i32> {
    if parts
        .first()
        .is_some_and(|p| p.name == "monument/building" || p.name == "woodland_mansion/entrance")
    {
        return parts.iter().map(roof_cut).collect();
    }
    let rooms: Vec<_> = parts
        .iter()
        .filter_map(|p| Some((p, ceiling(p)?)))
        .collect();
    parts
        .iter()
        .map(|part| {
            if let Some(y) = ceiling(part) {
                return y;
            }
            rooms
                .iter()
                .find(|(room, _)| contains_center(room, part))
                .map_or(i32::MAX, |(_, y)| *y)
        })
        .collect()
}

fn contains_center(room: &Part, part: &Part) -> bool {
    (0..3).all(|axis| {
        let mid = (part.min[axis] + part.max[axis]).div_euclid(2);
        (room.min[axis]..=room.max[axis]).contains(&mid)
    })
}
