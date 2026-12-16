// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use armor::{INLAYS, METALS, PATTERNS, Piece, SLOTS};

#[test]
fn portrait_combines_face_and_hat_without_neighboring_texels() {
    let mut skin = Skin::preset("Steve", false);
    skin.pixels.put_pixel(8, 8, image::Rgba([4, 8, 16, 255]));
    skin.pixels.put_pixel(40, 8, image::Rgba([0, 0, 0, 0]));
    skin.pixels.put_pixel(41, 8, image::Rgba([20, 22, 24, 255]));
    let portrait = skin.head();
    let bytes = portrait.as_bytes(0).unwrap();
    assert_eq!(&bytes[..4], &[16, 8, 4, 255]);
    assert_eq!(&bytes[32..36], &[24, 22, 20, 255]);
}

#[cfg(debug_assertions)]
#[test]
fn fitting_room_equips_and_clears_individual_pieces() -> gpui::Result<()> {
    use axlauncher_ui::{Palette, WindowOptions, kit, px, size};
    use gpui::{Modifiers, TestAppContext, VisualTestContext};
    let root = crate::test_tempfile::tempdir()?;
    let data = axlauncher_storage::DataDir::isolated(root.path())?;
    let (snapshot, _lifecycle) = axlauncher_core::host_bootstrap::start(Ok(data))?;
    let startup = crate::Startup::from_snapshot(snapshot);
    let app = TestAppContext::single();
    let (handle, view) = app.update(|cx| {
        Palette::Dark.install(cx);
        cx.set_reduce_motion(true);
        kit::open_window(WindowOptions::default(), cx, |window, cx| {
            cx.new(|cx| crate::panel::RootView::new(startup, window, cx))
        })
    })?;
    let mut window = VisualTestContext::from_window(handle, &app);
    window.simulate_resize(size(px(1250.), px(950.)));
    let studio = app.read(|cx| view.read(cx).accounts.read(cx).appearance.studio.clone());
    window.run_until_parked();
    let accounts = app.read(|cx| view.read(cx).accounts.clone());
    check_account_switch(&mut window, &accounts);
    let account = rail(&mut window, "navigate-accounts");
    let settings = rail(&mut window, "navigate-settings");
    assert!(account.bottom() <= settings.top());
    window.simulate_click(account.center(), Modifiers::default());
    try_armor(&mut window);
    app.read(|cx| {
        let model = studio.read(cx);
        assert!(model.image.is_some());
        assert_eq!(model.preset, Some("Alex"));
        assert_eq!(model.equipment.pieces[0].inlay, "gold");
        assert_eq!(model.equipment.pieces[3].material, Some("iron"));
        assert_ne!(model.orbit.yaw, Orbit::default().yaw);
    });
    let clear = window.debug_bounds("clear-armor").unwrap();
    window.simulate_click(clear.center(), Modifiers::default());
    window.simulate_click(settings.center(), Modifiers::default());
    window.run_until_parked();
    app.read(|cx| {
        let model = studio.read(cx);
        assert!(
            model
                .equipment
                .pieces
                .iter()
                .all(|piece| piece.material.is_none())
        );
        assert!(model.render_task.is_none() && model.wake.is_none() && model.image.is_none());
    });
    app.quit();
    Ok(())
}

#[cfg(debug_assertions)]
fn check_account_switch(window: &mut gpui::VisualTestContext, accounts: &Entity<AccountsPanel>) {
    use axlauncher_core::desktop::accounts::{Account, AccountId, AccountSnapshot, LauncherId};
    let launcher = LauncherId::new("ac623055-ddf7-4b0c-bf84-add27126654f".parse().unwrap());
    let first = AccountId::Offline("00000000-0000-0000-0000-000000000000".parse().unwrap());
    let second = AccountId::Offline("00000000-0000-0000-0000-000000000001".parse().unwrap());
    accounts.update(window, |panel, cx| {
        for id in [first, second] {
            let account = Account::new(id, "Local".into(), None, None);
            panel.snapshot = Some(AccountSnapshot::new(
                vec![],
                launcher,
                vec![account],
                Some(id),
            ));
            panel.appearance_changed(cx);
        }
        let old = AccountKey::new(launcher, first);
        panel.finish_lookup(old, Ok(Skin::preset("Steve", false)), cx);
        let face = panel.head().unwrap();
        assert_eq!(
            face.as_bytes(0),
            Skin::fallback(Some(second)).head().as_bytes(0)
        );
        assert_eq!(
            face.as_bytes(0),
            panel.appearance.studio.read(cx).skin.head().as_bytes(0)
        );
    });
}

#[cfg(debug_assertions)]
fn rail(window: &mut gpui::VisualTestContext, id: &'static str) -> gpui::Bounds<Pixels> {
    window.update(|w, cx| {
        w.draw(cx).clear(cx);
        axlauncher_ui::accessibility_snapshots(w)
            .into_iter()
            .find(|node| node.path().last() == Some(&axlauncher_ui::ElementId::from(id)))
            .unwrap()
            .bounds()
    })
}

#[cfg(debug_assertions)]
fn try_armor(window: &mut gpui::VisualTestContext) {
    for id in [
        "skin-Alex",
        "armor.helmet-diamond",
        "studio.pattern-silence",
        "studio.inlay-gold",
        "slot-boots",
        "armor.boots-iron",
        "turn-right",
    ] {
        window.run_until_parked();
        window.update(|w, cx| w.draw(cx).clear(cx));
        let bounds = window.debug_bounds(id).unwrap_or_else(|| panic!("{id}"));
        window.simulate_click(bounds.center(), gpui::Modifiers::default());
    }
    window.run_until_parked();
}

#[test]
fn atlas_covers_each_supported_piece_pattern_and_inlay() {
    for (index, slot) in SLOTS.into_iter().enumerate() {
        assert!(texture::bundled(&armor::item(slot, None)).is_some());
        for material in METALS
            .into_iter()
            .filter(|name| index == 0 || *name != "turtle")
        {
            assert!(texture::bundled(&armor::item(slot, Some(material))).is_some());
            let piece = Piece {
                material: Some(material),
                ..Piece::default()
            };
            assert_eq!(piece.texture(index == 2).unwrap().dimensions(), (64, 32));
        }
    }
    for pattern in PATTERNS {
        let path = format!("item/{pattern}_armor_trim_smithing_template.png");
        assert!(texture::bundled(&path).is_some());
        check_patterns(pattern);
    }
}

fn check_patterns(pattern: &'static str) {
    for inlay in INLAYS {
        assert!(texture::bundled(&armor::ingredient(inlay)).is_some());
        let material = if METALS.contains(&inlay) {
            inlay
        } else {
            "diamond"
        };
        let piece = Piece {
            material: Some(material),
            pattern: Some(pattern),
            inlay,
        };
        for leggings in [true, false] {
            assert_eq!(piece.texture(leggings).unwrap().dimensions(), (64, 32));
        }
    }
}

#[test]
fn cape_art_faces_outward_and_reads_left_to_right_from_behind() {
    use image::{Rgba, RgbaImage};
    let cape = RgbaImage::from_fn(64, 32, |x, _| match x {
        1..=5 => Rgba([255, 0, 0, 255]),
        6..=10 => Rgba([0, 255, 0, 255]),
        12..=21 => Rgba([0, 0, 255, 255]),
        _ => Rgba([0; 4]),
    });
    let skin = Skin {
        pixels: RgbaImage::new(64, 64),
        slim: false,
        cape: Some(cape),
    };
    let render = |yaw| {
        let orbit = Orbit {
            yaw,
            pitch: 0.,
            zoom: 1.,
        };
        model::render(&skin, &Equipment::default(), orbit, 0.)
    };
    let rear = render(std::f32::consts::PI);
    let (x, y) = (rear.width() / 2, rear.height() / 2);
    assert!(rear.get_pixel(x - 30, y)[0] > 150);
    assert!(rear.get_pixel(x + 30, y)[1] > 150);
    assert!(render(0.).get_pixel(x, y)[2] > 150);
}

#[test]
fn skin_and_armor_are_visible_on_both_sides_of_the_model() {
    let skin = Skin::preset("Alex", true);
    let mut equipment = Equipment::default();
    let front = Orbit::default();
    let back = Orbit {
        yaw: front.yaw + std::f32::consts::PI,
        ..front
    };
    let bare = model::render(&skin, &equipment, front, 0.);
    let rear = model::render(&skin, &equipment, back, 0.);
    assert_ne!(bare, rear);
    assert!(bare.pixels().filter(|pixel| pixel[3] != 0).count() > 30000);
    for slot in 0..4 {
        equipment.equip(
            slot,
            Piece {
                material: Some("netherite"),
                pattern: Some("silence"),
                inlay: "gold",
            },
        );
    }
    let armored = model::render(&skin, &equipment, front, 0.);
    assert_ne!(bare, armored);
    assert_ne!(rear, model::render(&skin, &equipment, back, 0.));
    equipment.equip(
        0,
        Piece {
            material: Some("netherite"),
            ..Piece::default()
        },
    );
    assert_ne!(armored, model::render(&skin, &equipment, front, 0.));
}
