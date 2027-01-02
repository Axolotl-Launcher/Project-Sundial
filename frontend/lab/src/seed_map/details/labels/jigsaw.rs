// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use crate::i18n::tr;
use axlauncher_ui::App;

pub(in crate::seed_map::details) fn job<'a>(id: &'a str, cx: &App) -> &'a str {
    let key = match id {
        "armorer" => "seed-map.jigsaw.job-armorer",
        "butcher" => "seed-map.jigsaw.job-butcher",
        "cartographer" => "seed-map.jigsaw.job-cartographer",
        "cleric" => "seed-map.jigsaw.job-cleric",
        "farmer" => "seed-map.jigsaw.job-farmer",
        "fisherman" => "seed-map.jigsaw.job-fisherman",
        "fletcher" => "seed-map.jigsaw.job-fletcher",
        "leatherworker" => "seed-map.jigsaw.job-leatherworker",
        "librarian" => "seed-map.jigsaw.job-librarian",
        "mason" => "seed-map.jigsaw.job-mason",
        "shepherd" => "seed-map.jigsaw.job-shepherd",
        "toolsmith" => "seed-map.jigsaw.job-toolsmith",
        "weaponsmith" => "seed-map.jigsaw.job-weaponsmith",
        _ => return id,
    };
    tr(cx, key)
}

pub(in crate::seed_map::details) fn mob<'a>(id: &'a str, cx: &App) -> &'a str {
    let key = match id {
        "breeze" => "seed-map.jigsaw.mob-breeze",
        "bogged" => "seed-map.jigsaw.mob-bogged",
        "skeleton" => "seed-map.jigsaw.mob-skeleton",
        "stray" => "seed-map.jigsaw.mob-stray",
        "spider" => "seed-map.jigsaw.mob-spider",
        "cave_spider" => "seed-map.jigsaw.mob-cave-spider",
        "zombie" => "seed-map.jigsaw.mob-zombie",
        "baby_zombie" => "seed-map.jigsaw.mob-baby-zombie",
        "husk" => "seed-map.jigsaw.mob-husk",
        "slime" => "seed-map.jigsaw.mob-slime",
        "silverfish" => "seed-map.jigsaw.mob-silverfish",
        "magma_cube" => "seed-map.jigsaw.mob-magma-cube",
        "vindicator" => "seed-map.jigsaw.mob-vindicator",
        "evoker" => "seed-map.jigsaw.mob-evoker",
        "iron_golem" => "seed-map.jigsaw.mob-iron-golem",
        "allay" => "seed-map.jigsaw.mob-allay",
        _ => return id,
    };
    tr(cx, key)
}

pub(super) fn table_key(path: &str) -> Option<&'static str> {
    Some(match path {
        "chests/woodland_mansion" => "seed-map.mansion.loot",
        "archaeology/trail_ruins_common" => "seed-map.trail.common",
        "archaeology/trail_ruins_rare" => "seed-map.trail.rare",
        "chests/ancient_city" => "seed-map.jigsaw.loot-chests-ancient-city",
        "chests/ancient_city_ice_box" => "seed-map.jigsaw.loot-chests-ancient-city-ice-box",
        "chests/village/village_plains_house" => "seed-map.jigsaw.loot-chests-village-plains-house",
        "chests/village/village_desert_house" => "seed-map.jigsaw.loot-chests-village-desert-house",
        "chests/village/village_taiga_house" => "seed-map.jigsaw.loot-chests-village-taiga-house",
        "chests/village/village_savanna_house" => {
            "seed-map.jigsaw.loot-chests-village-savanna-house"
        }
        "chests/village/village_snowy_house" => "seed-map.jigsaw.loot-chests-village-snowy-house",
        "chests/village/village_temple" => "seed-map.jigsaw.loot-chests-village-temple",
        "chests/village/village_tannery" => "seed-map.jigsaw.loot-chests-village-tannery",
        "chests/trial_chambers/entrance" => "seed-map.jigsaw.loot-chests-trial-entrance",
        "chests/trial_chambers/corridor" => "seed-map.jigsaw.loot-chests-trial-corridor",
        "chests/trial_chambers/intersection" => "seed-map.jigsaw.loot-chests-trial-intersection",
        "chests/trial_chambers/intersection_barrel" => {
            "seed-map.jigsaw.loot-chests-trial-intersection-barrel"
        }
        "chests/trial_chambers/supply" => "seed-map.jigsaw.loot-chests-trial-supply",
        "chests/trial_chambers/reward" => "seed-map.jigsaw.loot-chests-trial-reward",
        "dispensers/trial_chambers/chamber" => "seed-map.jigsaw.loot-dispensers-trial-chamber",
        "dispensers/trial_chambers/corridor" => "seed-map.jigsaw.loot-dispensers-trial-corridor",
        "dispensers/trial_chambers/water" => "seed-map.jigsaw.loot-dispensers-trial-water",
        "pots/trial_chambers/corridor" => "seed-map.jigsaw.loot-pots-trial-corridor",
        "chests/village/village_armorer" => "seed-map.jigsaw.job-armorer",
        "chests/village/village_butcher" => "seed-map.jigsaw.job-butcher",
        "chests/village/village_cartographer" => "seed-map.jigsaw.job-cartographer",
        "chests/village/village_fisher" => "seed-map.jigsaw.job-fisherman",
        "chests/village/village_fletcher" => "seed-map.jigsaw.job-fletcher",
        "chests/village/village_mason" => "seed-map.jigsaw.job-mason",
        "chests/village/village_shepherd" => "seed-map.jigsaw.job-shepherd",
        "chests/village/village_toolsmith" => "seed-map.jigsaw.job-toolsmith",
        "chests/village/village_weaponsmith" => "seed-map.jigsaw.job-weaponsmith",
        _ => return None,
    })
}

pub(super) fn piece(id: &str, cx: &App) -> Option<String> {
    let (family, path) = id.split_once('/')?;
    let leaf = path.rsplit('/').next()?;
    let group = path.split('/').next()?;
    let key = match (family, group) {
        ("trial_chambers", "chamber") => "seed-map.jigsaw.chamber",
        ("trial_chambers", "corridor") => "seed-map.jigsaw.corridor",
        ("trial_chambers", "hallway") => "seed-map.jigsaw.hallway",
        ("trial_chambers", "intersection") => "seed-map.jigsaw.intersection",
        ("trial_chambers", "chests") => "seed-map.jigsaw.chest",
        ("trial_chambers", "dispensers") => "seed-map.jigsaw.dispenser",
        ("trial_chambers", "spawner") => "seed-map.jigsaw.trial-spawner",
        ("trial_chambers", "reward") => "seed-map.jigsaw.vault",
        ("trial_chambers", _) => "seed-map.jigsaw.decor",
        ("ancient_city", "city_center") => "seed-map.jigsaw.tower",
        ("ancient_city", "walls") => "seed-map.jigsaw.wall",
        ("village", _) if path.contains("/streets/") => "seed-map.jigsaw.street",
        ("village", _) if path.contains("/houses/") => "seed-map.jigsaw.building",
        ("feature", _) => "seed-map.jigsaw.feature",
        ("village" | "ancient_city" | "bastion", _) => "seed-map.jigsaw.piece",
        _ => return None,
    };
    Some(format!("{} · {leaf}", tr(cx, key)))
}
