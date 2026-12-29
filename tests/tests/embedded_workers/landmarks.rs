// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Compare map, inspector and loot replies for fixed surface structures.

use super::run;
use axlauncher_core::desktop::{
    data::DataRoot,
    seed_map::{
        Dimension, Feature, Layout, Marker, Renderer, World,
        structure::{ContainerKind, LandmarkKind, MansionPart},
    },
};

pub(super) fn verify(renderer: &Renderer, data: &DataRoot) {
    let world = World::new("12345", "26.4", Dimension::Overworld, 64).unwrap();
    for (kind, at, pieces, inventories) in [
        (Feature::Outpost, [-416, 4656], 17, 1),
        (Feature::Monument, [608, -1840], 34, 0),
        (Feature::Mansion, [4224, 8272], 572, 5),
        (Feature::TrailRuins, [1328, 336], 20, 114),
    ] {
        let marker = Marker {
            kind,
            at,
            ship: None,
        };
        let layout = run(renderer.structure(data, world, marker)).unwrap();
        assert!(
            layout.insight.supported && !layout.partial && !layout.relative_height,
            "{kind:?}"
        );
        assert_eq!(layout.parts.len(), pieces, "{kind:?}");
        assert_eq!(layout.insight.containers().len(), inventories);
        assert_eq!(
            layout.insight,
            run(renderer.insight(data, world, marker)).unwrap()
        );
        let footprints = run(renderer.footprints(data, world, marker)).unwrap();
        assert_eq!(footprints.len(), pieces);
        for (id, part) in footprints.iter().enumerate() {
            assert_eq!(part.min, layout.parts[id].min);
            assert_eq!(part.max, layout.parts[id].max);
            assert_eq!(part.name, layout.parts[id].name);
        }
        geometry(&layout);
        match kind {
            Feature::Monument => monument(&layout),
            Feature::Mansion => mansion(&layout),
            Feature::Outpost => outpost(&layout),
            Feature::TrailRuins => archaeology(renderer, data, world, marker, &layout),
            _ => unreachable!(),
        }
    }
    camps(renderer, data, world);
    legacy(renderer, data);
}

fn geometry(layout: &Layout) {
    assert!(!layout.blocks.is_empty());
    for b in &layout.blocks {
        let part = &layout.parts[b.part];
        assert!(!part.is_guide());
        assert!(
            (0..3).all(|i| (part.min[i]..=part.max[i]).contains(&b.at[i])),
            "block {:?} outside {part:?}",
            b.at
        );
    }
    for c in layout.insight.containers() {
        let position = [c.x, c.y.unwrap(), c.z];
        assert!(
            layout
                .blocks
                .iter()
                .any(|b| b.at == position && b.part == c.piece),
            "{c:?} missing from {:?}",
            layout.parts[c.piece]
        );
    }
}

fn monument(layout: &Layout) {
    // Solid blocks by height in the Java 26.4 building at seed 12345,
    // chunk (38, -115), excluding the supports below Y 39.
    let mut layers = [0_u16; 23];
    for block in &layout.blocks {
        layers[(block.at[1] - 39) as usize] += 1;
    }
    assert_eq!(
        layers,
        [
            3196, 1013, 887, 946, 1919, 849, 740, 822, 1279, 330, 288, 332, 480, 194, 60, 52, 100,
            4, 4, 4, 8, 12, 0,
        ]
    );
    assert_eq!(
        layout
            .blocks
            .iter()
            .filter(|b| b.color == [213, 253, 240])
            .count(),
        122
    );
    let markers = || layout.insight.markers();
    assert_eq!(
        markers()
            .filter(|m| m.kind == LandmarkKind::ElderGuardian)
            .count(),
        3
    );
    let rooms: Vec<_> = markers()
        .filter(|m| m.kind == LandmarkKind::SpongeRoom)
        .collect();
    assert_eq!(rooms.len(), 4);
    assert_eq!(rooms.iter().map(|m| m.amount.unwrap()).sum::<u32>(), 122);
    let gold = markers()
        .find(|m| m.kind == LandmarkKind::GoldBlock)
        .unwrap();
    assert_eq!(gold.amount, Some(8));
    for m in rooms.into_iter().chain([gold]) {
        assert!(
            layout
                .blocks
                .iter()
                .any(|b| b.at == [m.x, m.y, m.z] && b.part == m.piece)
        );
    }
}

fn mansion(layout: &Layout) {
    let secrets = layout
        .insight
        .pieces()
        .filter(|p| p.role == Some(MansionPart::Secret))
        .map(|p| (p.id, p.floor.unwrap()))
        .collect::<Vec<_>>();
    assert_eq!(secrets, [(366, 1), (570, 3)]);
    assert!(layout.insight.pieces().any(|p| p.mirror != 0));
    let diamond = layout
        .insight
        .markers()
        .find(|m| m.kind == LandmarkKind::DiamondBlock)
        .unwrap();
    assert_eq!(diamond.piece, 366);
    assert_eq!([diamond.x, diamond.y, diamond.z], [4194, 75, 8314]);
    assert!(
        layout
            .blocks
            .iter()
            .any(|b| b.at == [4194, 75, 8314] && b.part == 366)
    );
}

fn outpost(layout: &Layout) {
    assert_eq!(layout.insight.pieces().len(), 13);
    assert_eq!(layout.insight.containers().next().unwrap().piece, 2);
    let names: Vec<_> = layout.insight.pieces().map(|p| p.name.as_str()).collect();
    for expected in [
        "feature_targets",
        "feature_tent1",
        "feature_logs",
        "feature_cage1",
        "feature_cage_with_allays",
    ] {
        assert!(names.iter().any(|name| name.ends_with(expected)));
    }
    let sites = |name| {
        layout
            .insight
            .markers()
            .filter(|m| m.mob.as_deref() == Some(name))
            .count()
    };
    assert_eq!(sites("allay"), 3);
    assert_eq!(sites("iron_golem"), 1);
}

fn archaeology(
    renderer: &Renderer,
    data: &DataRoot,
    world: World,
    marker: Marker,
    layout: &Layout,
) {
    assert_eq!(
        layout
            .insight
            .containers()
            .filter(|c| c.rare_archaeology())
            .count(),
        30
    );
    let containers = layout.insight.containers().cloned().collect::<Vec<_>>();
    let group = run(renderer.loot_many(data, world, marker, &containers));
    assert_eq!(group.len(), containers.len());
    for (c, batched) in containers.iter().zip(group) {
        assert_eq!(c.kind, ContainerKind::SuspiciousGravel);
        let loot = run(renderer.loot(data, world, marker, c)).unwrap();
        assert_eq!(batched.as_ref().unwrap(), &loot, "container {}", c.id);
        assert!(loot.supported && !loot.estimated && !loot.truncated);
        assert_eq!(loot.items.len(), 1);
        assert_eq!(loot.items[0].count, 1);
        match c.id {
            0 => assert_eq!(loot.items[0].id, "minecraft:red_candle"),
            6 => assert_eq!(
                loot.items[0].id,
                "minecraft:raiser_armor_trim_smithing_template"
            ),
            _ => {}
        }
    }
}

fn camps(renderer: &Renderer, data: &DataRoot, world: World) {
    // Tent 8 is in forest even though its chunk origin is in taiga.
    let marker = Marker {
        kind: Feature::AbandonedCamp,
        at: [2976, -1152],
        ship: None,
    };
    let insight = run(renderer.insight(data, world, marker)).unwrap();
    let variant = insight.variant().unwrap();
    assert_eq!((variant.start, variant.biome), (8, 4));
    assert_eq!(insight.containers().len(), 2);
    let river = Marker {
        at: [-1968, -816],
        ..marker
    };
    let rejected = run(renderer.insight(data, world, river)).unwrap();
    assert!(!rejected.supported);
    assert_eq!(rejected.containers().len(), 0);
}

fn legacy(renderer: &Renderer, data: &DataRoot) {
    for (kind, version) in [(Feature::Mansion, "1.11"), (Feature::Monument, "1.8.9")] {
        let world = World::new("0", version, Dimension::Overworld, 64).unwrap();
        let marker = Marker {
            kind,
            at: [0, 0],
            ship: None,
        };
        let layout = run(renderer.structure(data, world, marker)).unwrap();
        assert!(!layout.blocks.is_empty() && !layout.partial);
        let insight = &layout.insight;
        assert!(insight.has_limit("legacy_decoration"));
        if kind == Feature::Mansion {
            assert_eq!(
                insight
                    .markers()
                    .filter(|m| m.kind == LandmarkKind::UnseededChest)
                    .count(),
                3
            );
            let chest = insight.containers().next().unwrap();
            let loot = run(renderer.loot(data, world, marker, chest)).unwrap();
            assert_eq!(loot.items[0].id, "minecraft:iron_axe");
            assert_eq!(loot.items[0].enchantments[0].id, "efficiency");
            assert_eq!(loot.items[0].enchantments[0].level, 1);
        } else {
            let rooms = insight
                .markers()
                .filter(|m| m.kind == LandmarkKind::SpongeRoom);
            assert_eq!(rooms.inspect(|m| assert!(m.amount.is_none())).count(), 2);
        }
    }
    for (kind, version) in [
        (Feature::Mansion, "1.10.2"),
        (Feature::Monument, "1.7.10"),
        (Feature::Outpost, "1.13.2"),
        (Feature::TrailRuins, "1.19.4"),
    ] {
        let world = World::new("0", version, Dimension::Overworld, 64).unwrap();
        let marker = Marker {
            kind,
            at: [0, 0],
            ship: None,
        };
        let layout = run(renderer.structure(data, world, marker)).unwrap();
        assert!(
            !layout.insight.supported && layout.parts.is_empty(),
            "{kind:?} in {version}"
        );
        assert!(layout.insight.has_limit("layout_unavailable"));
    }
}
