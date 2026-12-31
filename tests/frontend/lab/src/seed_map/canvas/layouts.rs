use super::*;

fn piece(name: &str, half: i32) -> Part {
    Part {
        name: name.into(),
        min: [-half, 0, -half],
        max: [half, 8, half],
        eyes: None,
        portal: false,
    }
}

#[test]
fn a_small_feature_keeps_its_icon_until_the_outline_is_clickable() {
    let small = Footprint::new(vec![piece("ruined_portal", 6)]).unwrap();
    assert!(!small.large_enough(2.));
    assert!(small.large_enough(0.5));
    let guide = piece("pillager_outpost/base_plate", 120);
    assert!(Footprint::new(vec![guide]).is_none());
}

#[test]
fn clicking_an_unlabelled_footprint_cycles_rooms_without_losing_indices() -> gpui::Result<()> {
    let app = gpui::TestAppContext::single();
    let (mut window, panel) = crate::seed_map::tests::map_window(&app, true)?;
    let marker = marker(0);
    let layout = Footprint::new(vec![
        piece("pillager_outpost/feature_plate", 120),
        piece("hall", 20),
        piece("room", 6),
    ])
    .unwrap();
    assert_eq!(layout.min, [-20, -20]);
    let center = window.update(|_, cx| {
        panel.update(cx, |map, _| {
            map.camera.scale = 1.;
            map.layouts.entries.insert(marker, Entry::Ready(layout));
            map.layouts.retain_nearby(&[marker]);
            map.camera.bounds.center()
        })
    });
    for index in [2, 1, 2] {
        window.simulate_click(center, gpui::Modifiers::default());
        app.read(|cx| {
            let map = panel.read(cx);
            assert_eq!(map.selected_marker(), Some(marker));
            assert_eq!(map.focused_part(), Some(index));
        });
    }
    app.quit();
    Ok(())
}

fn marker(x: i32) -> Marker {
    Marker {
        kind: Feature::Stronghold,
        at: [x, 0],
        ship: None,
    }
}

#[test]
fn layout_cache_keeps_nearby_results_and_only_the_running_request() {
    let (near, far, running) = (marker(0), marker(1000), marker(2000));
    let mut layouts = MapLayouts::default();
    layouts.entries.extend([
        (near, Entry::Failed),
        (far, Entry::Failed),
        (running, Entry::Pending),
    ]);
    layouts.retain_nearby(&[near]);
    assert!(layouts.entries.contains_key(&near));
    assert!(!layouts.entries.contains_key(&far));
    assert!(layouts.entries.contains_key(&running));
    layouts.entries.insert(running, Entry::Failed);
    layouts.retain_nearby(&[]);
    assert!(layouts.entries.is_empty());
}
