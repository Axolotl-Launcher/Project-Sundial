// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Fixed Java starts pass through the packaged C worker, Rust owner and desktop facade.

use super::run;
use axlauncher_core::desktop::{
    data::DataRoot,
    seed_map::{
        Dimension, Feature, Layout, Marker, Renderer, World,
        structure::{ContainerKind, LandmarkKind, container_anchor},
    },
};
use std::collections::HashSet;

pub(super) fn verify(renderer: &Renderer, data: &DataRoot) {
    empty_chests(renderer, data);
    changed_loot_tables(renderer, data);
    for (kind, at, pieces, inventories) in [
        (Feature::TrialChambers, [0, 224], 274, 71),
        (Feature::Village, [160, 880], 107, 2),
        (Feature::Bastion, [192, 320], 172, 5),
        (Feature::AncientCity, [-288, -288], 90, 19),
    ] {
        let dimension = if kind == Feature::Bastion {
            Dimension::Nether
        } else {
            Dimension::Overworld
        };
        let world = World::new("12345", "1.21.11", dimension, 64).unwrap();
        let marker = Marker {
            kind,
            at,
            ship: None,
        };
        let layout = run(renderer.structure(data, world, marker)).unwrap();
        let insight = &layout.insight;
        assert!(
            insight.supported && !layout.partial && !layout.relative_height,
            "{kind:?}"
        );
        assert_eq!(layout.parts.len(), pieces, "{kind:?}");
        assert_eq!(insight.containers().len(), inventories);
        assert_eq!(
            insight,
            &run(renderer.insight(data, world, marker)).unwrap()
        );
        let footprints = run(renderer.footprints(data, world, marker)).unwrap();
        assert_eq!(footprints.len(), pieces);
        for (i, part) in footprints.iter().enumerate() {
            assert_eq!(part.min, layout.parts[i].min);
            assert_eq!(part.max, layout.parts[i].max);
        }
        assert!(!layout.blocks.is_empty(), "{kind:?}");
        assert!(layout.blocks.is_sorted_by_key(|block| {
            let [x, y, z] = block.at;
            [y, z, x]
        }));
        for block in &layout.blocks {
            let part = &layout.parts[block.part];
            assert!(
                (0..3).all(|i| (part.min[i]..=part.max[i]).contains(&block.at[i])),
                "{part:?}"
            );
        }
        verify_points(&layout, kind);
        loot(renderer, data, world, marker, &layout);
    }
}

/// These chests have the same positions across the release boundary. Their
/// 26.4 loot tables add one new item each, checked against the Java server.
fn changed_loot_tables(renderer: &Renderer, data: &DataRoot) {
    for (kind, at, piece, item) in [
        (
            Feature::Igloo,
            [832, 1856],
            9,
            "minecraft:music_disc_flurry",
        ),
        (
            Feature::AncientCity,
            [-288, -288],
            16,
            "minecraft:chiseled_soulshale",
        ),
    ] {
        let marker = Marker {
            kind,
            at,
            ship: None,
        };
        for (version, expected) in [("26.3", 0), ("26.4", 1)] {
            let world = World::new("12345", version, Dimension::Overworld, 0).unwrap();
            let layout = run(renderer.structure(data, world, marker)).unwrap();
            assert!(
                !layout.partial && !layout.blocks.is_empty(),
                "{kind:?} {version}"
            );
            let chest = layout
                .insight
                .containers()
                .find(|c| c.piece == piece)
                .unwrap();
            let (part, y) = container_anchor(&layout.parts, chest);
            let at = [chest.x, y.unwrap(), chest.z];
            assert!(
                layout
                    .blocks
                    .iter()
                    .any(|block| block.part == part && block.at == at),
                "{kind:?} {version} missing chest block at {at:?}"
            );
            let loot = run(renderer.loot(data, world, marker, chest)).unwrap();
            assert!(loot.supported && !loot.truncated);
            let count: u32 = loot
                .items
                .iter()
                .filter(|i| i.id == item)
                .map(|i| i.count)
                .sum();
            assert_eq!(count, expected, "{kind:?} {version}");
        }
    }
}

fn verify_points(layout: &Layout, kind: Feature) {
    let insight = &layout.insight;
    match kind {
        Feature::TrialChambers => trial_chambers(layout),
        Feature::Village => {
            assert!(insight.professions().any(|entry| entry == ("farmer", 2)));
            assert!(insight.professions().any(|entry| entry == ("cleric", 1)));
            assert_eq!(
                insight
                    .containers()
                    .map(|c| c.estimated)
                    .collect::<Vec<_>>(),
                [true, false]
            );
            assert!(insight.has_limit("loot_seed_estimated"));
        }
        Feature::AncientCity => assert!(!insight.has_limit("loot_seed_estimated")),
        Feature::Bastion => {
            assert_eq!(insight.markers().len(), 1);
            let spawner = insight.markers().next().unwrap();
            assert_eq!(spawner.kind, LandmarkKind::Spawner);
            assert_eq!(spawner.mob.as_deref(), Some("magma_cube"));
        }
        _ => unreachable!(),
    }
}

fn trial_chambers(layout: &Layout) {
    let insight = &layout.insight;
    let cells: HashSet<_> = layout.blocks.iter().map(|block| block.at).collect();
    assert_eq!(cells.len(), 68_272);
    for container in insight.containers() {
        assert!(cells.contains(&[container.x, container.y.unwrap(), container.z]));
    }
    for point in insight.markers() {
        assert!(cells.contains(&[point.x, point.y, point.z]));
    }
    for (kind, expected) in [
        (ContainerKind::DecoratedPot, 54),
        (ContainerKind::Barrel, 6),
        (ContainerKind::Dispenser, 6),
        (ContainerKind::Chest, 5),
    ] {
        assert_eq!(
            insight.containers().filter(|c| c.kind == kind).count(),
            expected
        );
    }
    for (kind, expected) in [
        (LandmarkKind::Vault, 32),
        (LandmarkKind::OminousVault, 7),
        (LandmarkKind::TrialSpawner, 19),
        (LandmarkKind::Barrel, 10),
    ] {
        assert_eq!(
            insight.markers().filter(|m| m.kind == kind).count(),
            expected
        );
    }
    assert_eq!(
        insight
            .markers()
            .filter(|m| m.mob.as_deref() == Some("bogged"))
            .count(),
        9
    );
}

fn loot(renderer: &Renderer, data: &DataRoot, world: World, marker: Marker, layout: &Layout) {
    let containers = layout.insight.containers().cloned().collect::<Vec<_>>();
    let group = run(renderer.loot_many(data, world, marker, &containers));
    assert_eq!(group.len(), containers.len());
    for (c, batched) in containers.iter().zip(group) {
        let result = run(renderer.loot(data, world, marker, c)).unwrap();
        assert_eq!(batched.as_ref().unwrap(), &result, "container {}", c.id);
        assert!(result.supported && !result.truncated, "{c:?}: {result:?}");
        assert_eq!(result.estimated, c.estimated);
        let expected = match (marker.kind, c.id) {
            (Feature::TrialChambers, 0) => ("minecraft:string", 3),
            (Feature::TrialChambers, 1) => ("minecraft:bamboo_planks", 13),
            (Feature::TrialChambers, 4) => ("minecraft:diamond", 2),
            (Feature::TrialChambers, 62) => ("minecraft:water_bucket", 1),
            (Feature::Village, 0) => ("minecraft:apple", 6),
            (Feature::Bastion, 0) => ("minecraft:crying_obsidian", 9),
            (Feature::AncientCity, 0) => ("minecraft:golden_apple", 1),
            (Feature::AncientCity, 1) => ("minecraft:sculk", 17),
            _ => continue,
        };
        assert!(
            result
                .items
                .iter()
                .any(|item| (item.id.as_str(), item.count) == expected),
            "{c:?}: {result:?}"
        );
    }
}

/// Early trial chambers include empty chests alongside seeded containers.
fn empty_chests(renderer: &Renderer, data: &DataRoot) {
    let world = World::new("12345", "1.21.1", Dimension::Overworld, 64).unwrap();
    let marker = Marker {
        kind: Feature::TrialChambers,
        at: [-1008, -496],
        ship: None,
    };
    let insight = run(renderer.insight(data, world, marker)).unwrap();
    let empty = insight
        .markers()
        .find(|m| m.kind == LandmarkKind::Chest)
        .unwrap();
    assert!(empty.table.is_none());
    assert!(
        insight
            .containers()
            .all(|c| (c.x, c.y, c.z) != (empty.x, Some(empty.y), empty.z))
    );
}
