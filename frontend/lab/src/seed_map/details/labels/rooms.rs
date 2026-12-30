// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Names for procedural rooms and the structures with several similar templates.

use crate::i18n::tr;
use axlauncher_ui::App;

pub(super) fn piece(id: &str, cx: &App) -> Option<String> {
    let (family, path) = id.split_once('/')?;
    let key = match family {
        "monument" => monument(path)?,
        "pillager_outpost" => match path {
            "feature_tent1" | "feature_tent2" => {
                return Some(super::numbered(
                    "seed-map.names.tent",
                    super::trailing_number(path)?,
                    cx,
                ));
            }
            "feature_logs" => "seed-map.outpost.logs",
            "feature_targets" => "seed-map.outpost.targets",
            "feature_cage1" => "seed-map.outpost.golem",
            "feature_cage2" => "seed-map.outpost.cage",
            "feature_cage_with_allays" => "seed-map.outpost.allay",
            _ => return None,
        },
        "woodland_mansion" => {
            let label = tr(cx, mansion(path)?);
            let size = path
                .split_once('_')
                .and_then(|(size, _)| size.split_once('x'));
            return Some(match size {
                Some((w, d)) => format!("{label} · {w}×{d}"),
                None => label.to_owned(),
            });
        }
        "trail_ruins" => return trail(path, cx),
        _ => return None,
    };
    Some(tr(cx, key).to_owned())
}

fn monument(path: &str) -> Option<&'static str> {
    Some(match path {
        "building" => "seed-map.monument.shell",
        "entry" => "seed-map.monument.entry",
        "core" => "seed-map.monument.core",
        "double_x" => "seed-map.monument.wide",
        "double_y" => "seed-map.monument.tall",
        "double_z" => "seed-map.monument.long",
        "double_xy" => "seed-map.monument.wide-tall",
        "double_yz" => "seed-map.monument.long-tall",
        "simple" => "seed-map.monument.room",
        "sponge" => "seed-map.monument.sponge-room",
        "wing" => "seed-map.monument.wing",
        "penthouse" => "seed-map.monument.penthouse",
        _ => return None,
    })
}

fn mansion(path: &str) -> Option<&'static str> {
    Some(match path {
        "entrance" => "seed-map.mansion.entrance",
        "corridor_floor" => "seed-map.jigsaw.corridor",
        "1x1_as1" | "1x2_s1" | "1x2_se1" => "seed-map.mansion.hidden-chest",
        "1x1_as2" => "seed-map.mansion.spider",
        "1x1_as3" => "seed-map.mansion.obsidian",
        "1x1_as4" => "seed-map.mansion.secret",
        "1x2_s2" => "seed-map.mansion.trap",
        "2x2_s1" => "seed-map.mansion.lava",
        "1x2_c_stairs" | "1x2_d_stairs" => "seed-map.mansion.stairs",
        "1x1_a1" => "seed-map.mansion.flowers",
        "1x1_a2" => "seed-map.mansion.spiral",
        "1x1_a3" => "seed-map.mansion.office",
        "1x1_a4" => "seed-map.mansion.checkerboard",
        "1x1_a5" => "seed-map.mansion.tulip",
        "1x1_b1" => "seed-map.mansion.birch",
        "1x1_b2" | "1x2_c1" | "2x2_b1" => "seed-map.mansion.dining",
        "1x1_b3" | "1x2_c2" | "1x2_d1" => "seed-map.mansion.bedroom",
        "1x1_b5" => "seed-map.mansion.allium",
        "1x2_a1" => "seed-map.mansion.banner",
        "1x2_a2" => "seed-map.mansion.wheat",
        "1x2_a3" => "seed-map.mansion.forge",
        "1x2_a4" => "seed-map.mansion.saplings",
        "1x2_a5" => "seed-map.mansion.wool",
        "1x2_a6" => "seed-map.mansion.axe",
        "1x2_a7" => "seed-map.mansion.mushrooms",
        "1x2_a8" => "seed-map.mansion.melons",
        "1x2_a9" | "2x2_a2" => "seed-map.mansion.storage",
        "1x2_b3" => "seed-map.mansion.logs",
        "1x2_b4" => "seed-map.mansion.arch",
        "1x2_b5" => "seed-map.mansion.face",
        "1x2_c3" | "1x2_d2" => "seed-map.mansion.dormitory",
        "1x1_b4" | "1x2_c4" | "2x2_b3" => "seed-map.mansion.library",
        "1x2_b1" | "1x2_b2" | "2x2_a1" => "seed-map.mansion.prison",
        "1x2_d3" => "seed-map.mansion.altar",
        "1x2_d4" => "seed-map.mansion.cat",
        "1x2_d5" => "seed-map.mansion.chicken",
        "2x2_a3" => "seed-map.mansion.statue",
        "2x2_a4" => "seed-map.mansion.garden",
        "2x2_b2" => "seed-map.mansion.meeting",
        "2x2_b4" => "seed-map.mansion.map",
        "2x2_b5" => "seed-map.mansion.arena",
        _ if path.starts_with("1x1_") => "seed-map.mansion.small",
        _ if path.starts_with("1x2_") => "seed-map.mansion.medium",
        _ if path.starts_with("2x2_") => "seed-map.mansion.large",
        _ if path.starts_with("roof") => "seed-map.mansion.roof",
        _ if path.starts_with("carpet_") => "seed-map.mansion.carpet",
        _ if path.starts_with("indoors_door_") => "seed-map.mansion.door",
        _ if path.starts_with("indoors_wall_") => "seed-map.mansion.partition",
        _ if path.contains("wall") => "seed-map.mansion.exterior",
        _ => return None,
    })
}

fn trail(path: &str, cx: &App) -> Option<String> {
    let (category, file) = path.split_once('/')?;
    let number = super::trailing_number(file);
    let group = file.rsplit_once('_').map_or(file, |(prefix, _)| prefix);
    let key = match (category, group) {
        ("roads", "road_end" | "long_road") => "seed-map.trail.end",
        ("roads", "road_spacer") => "seed-map.trail.link",
        ("roads", _) => "seed-map.jigsaw.street",
        ("decor", _) => "seed-map.jigsaw.decor",
        ("buildings", "group_full") => "seed-map.trail.group",
        ("buildings", "group_hall") => "seed-map.trail.hall",
        ("buildings", "group_lower") => "seed-map.trail.lower",
        ("buildings", "group_upper") => "seed-map.trail.upper",
        ("buildings", "group_room") => "seed-map.trail.room",
        ("buildings", "large_room") => "seed-map.trail.large",
        ("buildings" | "tower", "one_room") => "seed-map.trail.single",
        ("buildings", _) => "seed-map.jigsaw.building",
        ("tower", "platform") => "seed-map.trail.platform",
        ("tower", "stable") => "seed-map.trail.stable",
        ("tower", "tower_top") => "seed-map.trail.roof",
        ("tower", "hall") => "seed-map.trail.tower-hall",
        ("tower", "large_hall") => "seed-map.trail.large-hall",
        ("tower", _) => "seed-map.trail.tower",
        _ => return None,
    };
    let label = tr(cx, key);
    Some(match number {
        Some(n) => format!("{label} {n}"),
        None => label.to_owned(),
    })
}
