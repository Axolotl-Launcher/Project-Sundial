// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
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
    let (handle, view) = axlauncher_ui::test_window!(&app, |cx| {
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
    view.update_in(&mut window, |root, window, cx| {
        root.select_page(crate::panel::shell::Page::Accounts, window, cx);
    });
    check_management(&mut window, &accounts);
    check_skin_preview(&mut window, &accounts);
    try_armor(&mut window);
    app.read(|cx| {
        let model = studio.read(cx);
        assert!(model.image.is_some());
        assert_eq!(model.preview_name.as_deref(), Some("Alex"));
        assert!(model.equipment.elytra);
        assert_eq!(model.equipment.pieces[0].inlay, "gold");
        assert_eq!(model.equipment.pieces[3].material, Some("iron"));
        assert_ne!(model.orbit.yaw, Orbit::default().yaw);
    });
    click_skin_control(&mut window, "clear-armor");
    let frame = app.read(|cx| studio.read(cx).image.clone().unwrap());
    window.update(|window, _| assert!(window.has_image_atlas_entry(&frame)));
    let settings = rail(&mut window, "navigate-settings");
    window.simulate_click(settings.center(), Modifiers::default());
    window.run_until_parked();
    window.update(|window, _| assert!(!window.has_image_atlas_entry(&frame)));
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
    use axlauncher_core::desktop::accounts::{Account, AccountId, AccountSnapshot};
    let first = AccountId::Offline("00000000-0000-0000-0000-000000000000".parse().unwrap());
    let second = AccountId::Offline("00000000-0000-0000-0000-000000000001".parse().unwrap());
    accounts.update(window, |panel, cx| {
        for id in [first, second] {
            let id = AccountKey::new(id.uuid(), id);
            let account = Account::new(id, "LongPlayerName16".into(), None, None);
            panel.snapshot = Some(AccountSnapshot::new(1, vec![account], Some(id)));
            panel.appearance_changed(cx);
        }
        let old = AccountKey::new(first.uuid(), first);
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
fn check_management(window: &mut gpui::VisualTestContext, accounts: &Entity<AccountsPanel>) {
    use axlauncher_ui::{px, size};
    let click = |window: &mut gpui::VisualTestContext, id: &'static str| {
        window.run_until_parked();
        window.update(|w, cx| w.draw(cx).clear(cx));
        let bounds = window.debug_bounds(id).unwrap_or_else(|| panic!("{id}"));
        window.simulate_click(bounds.center(), gpui::Modifiers::default());
    };
    click(window, "account-capsule");
    window.run_until_parked();
    window.update(|w, cx| w.draw(cx).clear(cx));
    assert!(window.debug_bounds("menu-add-account").is_some());
    accounts.update(window, |panel, cx| panel.dismiss_menu(cx));
    window.run_until_parked();
    window.update(|w, cx| w.draw(cx).clear(cx));
    assert!(window.debug_bounds("menu-add-account").is_none());

    for width in [720., 1250.] {
        window.simulate_resize(size(px(width), px(950.)));
        click(window, "account-capsule");
        click(window, "menu-add-account");
        window.run_until_parked();
        window.update(|w, cx| w.draw(cx).clear(cx));
        let methods = window.debug_bounds("account-methods").unwrap();
        let microsoft = window.debug_bounds("add-microsoft-account").unwrap();
        let offline = window.debug_bounds("add-offline-account").unwrap();
        assert!(methods.left() >= px(0.) && methods.right() <= px(width));
        assert_eq!(microsoft.size, offline.size);
        assert_eq!(microsoft.top(), offline.top());
        assert!(microsoft.right() <= offline.left());
        click(window, "add-offline-account");
        window.simulate_keystrokes("a b c");
        window.run_until_parked();
        accounts.update(window, |panel, cx| {
            assert_eq!(panel.name.read(cx).value().as_ref(), "abc");
            assert!(!panel.custom_uuid);
        });
        click(window, "cancel-offline-account");
        accounts.update(window, |panel, _| {
            assert!(
                panel.dialog_step() == Some(crate::panel::accounts::render::DialogStep::Methods)
            );
        });
        let close = rail(window, "account-dialog-close");
        window.simulate_click(close.center(), gpui::Modifiers::default());
        window.run_until_parked();
        accounts.update(window, |panel, _| {
            assert!(panel.dialog_step().is_none() && panel.selected().is_some());
        });
    }
}

#[cfg(debug_assertions)]
fn check_skin_preview(window: &mut gpui::VisualTestContext, accounts: &Entity<AccountsPanel>) {
    use axlauncher_ui::{px, size};
    for width in [720., 1250.] {
        window.simulate_resize(size(px(width), px(720.)));
        window.run_until_parked();
        window.update(|w, cx| w.draw(cx).clear(cx));
        let stage = window.debug_bounds("model-stage").unwrap();
        let marker = window.debug_bounds("worn-skin").unwrap();
        assert!(
            window
                .debug_bounds("skin-Ari")
                .unwrap()
                .contains(&marker.center())
        );
        click_skin_control(window, "skin-Alex");
        click_skin_control(window, "studio.classic");
        assert_eq!(window.debug_bounds("model-stage").unwrap(), stage);
        assert_eq!(window.debug_bounds("worn-skin").unwrap(), marker);
        let apply = window.debug_bounds("apply-skin").unwrap();
        assert!(apply.right() <= px(width) && apply.bottom() <= px(720.));
        assert!(apply.left() >= window.debug_bounds("restore-skin").unwrap().right());
        accounts.update(window, |panel, cx| {
            let studio = panel.appearance.studio.read(cx);
            assert_eq!(studio.arm_model(), Some(false));
            assert!(studio.preview_changed());
            assert!(studio.account.slim);
            assert_eq!(panel.required_model(cx), Some(true));
        });
        click_skin_control(window, "default-skin");
        let cancel = rail(window, "quiet-confirmation-cancel");
        window.simulate_click(cancel.center(), gpui::Modifiers::default());
        window.run_until_parked();
        click_skin_control(window, "restore-skin");
        accounts.update(window, |panel, cx| {
            let studio = panel.appearance.studio.read(cx);
            assert!(studio.preview_name.is_none());
            assert_eq!(studio.arm_model(), Some(true));
        });
    }
}

#[cfg(debug_assertions)]
fn click_skin_control(window: &mut gpui::VisualTestContext, id: &'static str) {
    window.update(|w, cx| w.draw(cx).clear(cx));
    let bounds = window.debug_bounds(id).unwrap_or_else(|| panic!("{id}"));
    window.simulate_click(bounds.center(), gpui::Modifiers::default());
    window.run_until_parked();
    window.update(|w, cx| w.draw(cx).clear(cx));
}

#[cfg(debug_assertions)]
fn try_armor(window: &mut gpui::VisualTestContext) {
    use axlauncher_ui::{px, size};
    window.simulate_resize(size(px(1250.), px(950.)));
    window.run_until_parked();
    for id in [
        "skin-Alex",
        "studio.trims",
        "armor.helmet-diamond",
        "studio.pattern-silence",
        "studio.inlay-gold",
        "slot-boots",
        "armor.boots-iron",
        "elytra-toggle",
    ] {
        click_skin_control(window, id);
    }
    let start = window.debug_bounds("model-stage").unwrap().center();
    let end = start + gpui::point(gpui::px(50.), gpui::px(5.));
    let button = gpui::MouseButton::Left;
    let modifiers = gpui::Modifiers::default();
    window.simulate_mouse_down(start, button, modifiers);
    window.simulate_mouse_move(end, button, modifiers);
    window.simulate_mouse_up(end, button, modifiers);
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
        let orbit = Orbit { yaw, pitch: 0. };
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

#[test]
fn wings_use_the_cape_atlas_without_drawing_the_cape_or_replacing_the_chestplate() {
    use image::{Rgba, RgbaImage};
    let mut skin = Skin::preset("Steve", false);
    let mut equipment = Equipment::default();
    equipment.equip(
        1,
        Piece {
            material: Some("diamond"),
            ..Piece::default()
        },
    );
    let rear = Orbit {
        yaw: std::f32::consts::PI,
        ..Orbit::default()
    };
    equipment.elytra = true;
    let plain = model::render(&skin, &equipment, rear, 0.);
    let atlas = RgbaImage::from_fn(64, 32, |x, _| {
        if x < 22 {
            Rgba([255, 0, 0, 255])
        } else if x < 36 {
            Rgba([0; 4])
        } else {
            Rgba([0, 255, 0, 255])
        }
    });
    skin.cape = Some(atlas);
    let wings = model::render(&skin, &equipment, rear, 0.);
    assert_ne!(plain, wings);
    let front = model::render(&skin, &equipment, Orbit::default(), 0.);
    assert!(front.pixels().any(|pixel| pixel[1] > 150 && pixel[0] == 0));
    for x in [136, 248] {
        let pixel = wings.get_pixel(x, 220);
        assert!(pixel[1] > 150 && pixel[0] == 0);
    }
    assert!(!wings.pixels().any(|pixel| pixel[0] > 150 && pixel[1] == 0));
    equipment.elytra = false;
    assert_eq!(equipment.pieces[1].material, Some("diamond"));
    assert!(model::render(&skin, &equipment, rear, 0.).get_pixel(192, 220)[0] > 150);
}

#[test]
fn default_elytra_matches_the_bundled_vanilla_wings_texture() {
    use std::f32::consts::PI;
    let skin = Skin::preset("Steve", false);
    let mut equipment = Equipment::default();
    equipment.elytra = true;
    let rear = Orbit {
        yaw: PI,
        ..Orbit::default()
    };
    let bare = model::render(&skin, &equipment, rear, 0.);
    let vanilla = texture::bundled("entity/elytra.png").expect("bundled elytra texture");
    assert_eq!(vanilla.dimensions(), (64, 32));
    assert!(vanilla.get_pixel(36, 2)[3] > 0);
    let mut caped = skin;
    caped.cape = Some(vanilla);
    assert_eq!(model::render(&caped, &equipment, rear, 0.), bare);
}
