// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
#[path = "workshop/operations.rs"]
mod operations;
use axlauncher_ui::{Palette, WindowOptions, kit, set_interface_locale};
use gpui::{TestAppContext, VisualTestContext};

pub(crate) fn schematic_file() -> tempfile::NamedTempFile {
    let temp = tempfile::NamedTempFile::with_suffix(".schem").unwrap();
    let bytes=b"\x0a\0\0\x03\0\x07Version\0\0\0\x02\x02\0\x05Width\0\x02\x02\0\x06Height\0\x01\x02\0\x06Length\0\x01\x0a\0\x07Palette\x03\0\x0fminecraft:stone\0\0\0\x01\0\x07\0\x09BlockData\0\0\0\x02\x01\x01\0";
    std::fs::write(temp.path(), bytes).unwrap();
    temp
}

fn fixture() -> Doc {
    let temp = schematic_file();
    axlauncher_core::desktop::schematic::open(temp.path(), &AtomicBool::new(false)).unwrap()
}
#[test]
fn workshop_models_and_picking_follow_the_visible_surface() {
    let doc = fixture();
    let assets = Assets::get().unwrap();
    let state = &doc.palette()[1];
    assert_eq!(state.name, "minecraft:stone");
    let faces = assets.geometry(state);
    assert_eq!(faces.len(), 6);
    assert!(faces.iter().all(|f| f.uv[0] >= 0.));
    let size = [160, 120];
    let mut camera = Camera::fit(&doc, 0.);
    camera.center = [0.5; 3];
    for ortho in [true, false] {
        camera.ortho = ortho;
        let view = camera.view(size);
        let (eye, dir) = camera::ray(view, [0.; 2]);
        assert!(
            faces
                .iter()
                .any(|&face| camera::hit(face, eye, dir).is_some())
        );
        let pixels = software::render(size, view, faces.iter(), assets.atlas());
        assert_eq!(pixels[4 * (60 * 160 + 80) + 3], 255);
    }
}
#[cfg(feature = "gpu-tests")]
#[test]
fn workshop_gpu_draws_the_textured_surface() {
    use axlauncher_render::{Viewport, structure::Structure};
    assert!(Viewport::initialize_for_test());
    let doc = fixture();
    let assets = Assets::get().unwrap();
    let faces = assets.geometry(&doc.palette()[1]);
    let mut model = Structure::new(assets.atlas().width(), assets.atlas()).unwrap();
    model.update(&faces).unwrap();
    let mut target = Viewport::default();
    let mut camera = Camera::fit(&doc, 0.);
    camera.center = [0.5; 3];
    camera.pitch = 0.;
    camera.yaw = 0.;
    for ortho in [true, false] {
        camera.ortho = ortho;
        let view = camera.view([128, 128]);
        let pixels = model.draw(&mut target, [128, 128], &view, &[]).unwrap();
        let center = (64 * 128 + 64) * 4;
        assert_eq!(pixels[center + 3], 255);
        assert!(pixels[center] > 20);
        assert_eq!(pixels[3], 0);
    }
    camera.pitch = -0.75;
    camera.yaw = -0.5;
    camera.distance = 2.;
    for state in [
        block_state("chest", &[("facing", "south")]),
        block_state(
            "redstone_wire",
            &[("north", "up"), ("south", "side"), ("power", "15")],
        ),
    ] {
        model.update(&assets.geometry(&state)).unwrap();
        let view = camera.view([256, 256]);
        let pixels = model.draw(&mut target, [256, 256], &view, &[]).unwrap();
        assert!(
            pixels
                .as_chunks::<4>()
                .0
                .iter()
                .filter(|p| p[3] > 128)
                .count()
                > 500
        );
    }
}
fn block_state(id: &str, properties: &[(&str, &str)]) -> State {
    State {
        name: format!("minecraft:{id}"),
        properties: properties
            .iter()
            .map(|&(key, value)| (key.to_owned(), value.to_owned()))
            .collect(),
    }
}

#[test]
fn container_textures_and_double_chest_seams_follow_facing() {
    let assets = Assets::get().unwrap();
    for id in [
        "chest",
        "trapped_chest",
        "ender_chest",
        "waxed_oxidized_copper_chest",
    ] {
        let faces = assets.geometry(&block_state(id, &[]));
        assert_eq!(faces.len(), 18);
        assert!(
            faces
                .iter()
                .all(|face| face.uv[0] >= 0. && assets.opaque(*face, 0.5, 0.5))
        );
        assert_eq!(faces[8].origin[1], 14. / 16.);
        assert_eq!(faces[16].origin[2], 0.);
    }
    for (direction, axis, edge) in [
        ("south", 0, 0.),
        ("north", 0, 1.),
        ("east", 2, 1.),
        ("west", 2, 0.),
    ] {
        let half = |part| {
            assets.geometry(&block_state(
                "chest",
                &[("facing", direction), ("type", part)],
            ))
        };
        assert_eq!(half("left")[1].origin[axis], edge);
        assert_eq!(half("right")[0].origin[axis], 1. - edge);
    }
}
#[test]
fn sprite_textures_resolve_for_dust_and_panes() {
    let assets = Assets::get().unwrap();
    let dot = assets.geometry(&block_state("redstone_wire", &[]));
    assert_eq!(dot.len(), 2);
    assert!(assets.opaque(dot[0], 0.5, 0.5));
    assert!(!assets.opaque(dot[0], 0.01, 0.01));
    assert!(!assets.opaque(dot[0], 1., 1.));
    let wire = assets.geometry(&block_state(
        "redstone_wire",
        &[("power", "15"), ("north", "up"), ("south", "side")],
    ));
    assert_eq!(wire.len(), 6);
    assert!(
        wire.iter()
            .all(|face| face.uv[0] >= 0. && face.tint[0] > dot[0].tint[0])
    );
    assert!(wire.iter().any(|face| face.down[1].abs() > 0.9));
    let pane = assets.geometry(&block_state("red_stained_glass_pane", &[("east", "true")]));
    assert!(pane.iter().all(|face| face.uv[0] >= 0.));
}
#[test]
fn workshop_box_selection_and_history_restore_the_document() -> gpui::Result<()> {
    let app = TestAppContext::single();
    let (handle, view) = axlauncher_ui::test_window!(&app, |cx| {
        kit::init(cx);
        Palette::Dark.install(cx);
        set_interface_locale("zh-CN", cx);
        kit::open_window(WindowOptions::default(), cx, |window, cx| {
            cx.new(|cx| Workshop::new(window, cx))
        })
    })?;
    let mut window = VisualTestContext::from_window(handle, &app);
    check_start(&mut window, &view);
    operations::select_box(&mut window, &view);
    window.update(|window, cx| {
        view.update(cx, |editor, _| {
            assert_eq!(editor.editor.selection.len(), 2);
        });
        for panel in [
            Panel::Edit,
            Panel::Materials,
            Panel::Replace,
            Panel::Info,
            Panel::Export,
        ] {
            view.update(cx, |editor, cx| editor.tab(panel, window, cx));
            window.draw(cx).clear(cx);
        }
    });
    app.executor()
        .advance_clock(std::time::Duration::from_millis(500));
    check_layout(&mut window);
    window.update(|_, cx| {
        view.update(cx, |editor, cx| {
            operations::check_pending_frame(editor);
            editor.change(None, false, cx);
        });
    });
    window.run_until_parked();
    window.update(|_, cx| {
        view.update(cx, |editor, cx| {
            let count =
                |editor: &Workshop| editor.editor.doc.as_ref().unwrap().metadata().block_count;
            assert_eq!(count(editor), 0);
            operations::check_discard(editor, cx);
            let generation = editor.stage.generation.clone();
            editor.close(cx);
            assert!(!Arc::ptr_eq(&generation, &editor.stage.generation));
            assert!(editor.stage.image.is_none() && editor.stage.pixels.is_none());
            assert!(editor.stage.rebuild && editor.stage.dirty);
            editor.undo(false, cx);
            assert_eq!(count(editor), 2);
            editor.undo(true, cx);
            assert_eq!(count(editor), 0);
            editor.undo(false, cx);
            editor.expand("material", "minecraft:stone", cx);
        })
    });
    operations::check_asset_lifetime(&app, &view);
    check_replacement(&mut window, &view);
    app.quit();
    Ok(())
}

fn check_layout(window: &mut VisualTestContext) {
    for width in [720., 899., 900., 1440.] {
        window.simulate_resize(axlauncher_ui::size(
            axlauncher_ui::px(width),
            axlauncher_ui::px(800.),
        ));
        window.update(|window, cx| window.draw(cx).clear(cx));
        let stage = window.debug_bounds("workshop-stage").unwrap();
        let inspector = window.debug_bounds("workshop-inspector").unwrap();
        let clip = window.debug_bounds("workshop-dock-clip").unwrap();
        assert!(stage.right() < clip.left(), "{stage:?} {clip:?}");
        assert!(stage.right() < inspector.left());
        assert!(clip.size.width >= axlauncher_ui::px(240.), "{clip:?}");
        assert!(inspector.right() <= axlauncher_ui::px(width));
        assert!(
            stage.size.width > axlauncher_ui::px(300.)
                && stage.size.height > axlauncher_ui::px(200.),
            "{stage:?}"
        );
    }
}

fn check_start(window: &mut VisualTestContext, view: &Entity<Workshop>) {
    view.update(&mut *window, |tool, cx| {
        assert!(tool.cottage.is_none());
        tool.open(None, cx);
        tool.recent = vec![PathBuf::from(format!(
            "schematics/{}.litematic",
            "city".repeat(60)
        ))];
    });
    window.run_until_parked();
    window.update(|_, cx| {
        let cover = view.read(cx).cottage.as_ref().unwrap();
        assert!(cover.read(cx).pixels().upgrade().is_some());
    });
    for width in [720., 1440.] {
        window.simulate_resize(axlauncher_ui::size(
            axlauncher_ui::px(width),
            axlauncher_ui::px(640.),
        ));
        window.update(|window, cx| window.draw(cx).clear(cx));
        let drop = window.debug_bounds("workshop-drop").unwrap();
        assert!(drop.right() <= axlauncher_ui::px(width));
    }
}

fn check_replacement(window: &mut VisualTestContext, view: &Entity<Workshop>) {
    window.run_until_parked();
    window.update(|_, cx| {
        view.update(cx, |editor, cx| {
            assert_eq!(editor.editor.selection.len(), 2);
            let mut target = State {
                name: "minecraft:oak_log".into(),
                properties: BTreeMap::from([("axis".into(), "y".into())]),
            };
            editor.preview_replacement(target.clone(), cx);
            target.properties.insert("axis".into(), "z".into());
            editor.update_property(&target, cx);
            assert_eq!(
                editor.editor.doc.as_ref().unwrap().materials()[0].name,
                "minecraft:stone"
            );
            editor.replace(&target, cx);
        })
    });
    window.run_until_parked();
    window.update(|_, cx| {
        view.update(cx, |editor, cx| {
            assert_logs(editor.editor.doc.as_ref().unwrap());
            editor.unload(cx);
            assert!(editor.editor.doc.is_none());
            assert!(editor.stage.image.is_none());
        })
    });
}
fn portal_ring(assets: &Assets) -> Vec<axlauncher_render::structure::Face> {
    let mut faces = Vec::new();
    for (x, z) in (-2i32..=2).flat_map(|x| (-2i32..=2).map(move |z| (x, z))) {
        if x.abs() == 2 && z.abs() == 2 {
            continue;
        }
        let facing = match (x, z) {
            (-2, _) => "east",
            (2, _) => "west",
            (_, 2) => "north",
            (_, -2) => "south",
            _ => "",
        };
        let state = if facing.is_empty() {
            block_state("end_portal", &[])
        } else {
            block_state("end_portal_frame", &[("eye", "true"), ("facing", facing)])
        };
        for mut face in assets.geometry(&state) {
            face.origin = camera::add(face.origin, [x as f32, 0., z as f32]);
            faces.push(face);
        }
    }
    faces
}

#[test]
fn portal_surface_matches_the_frame_and_has_no_vertical_walls() {
    let assets = Assets::get().unwrap();
    let faces = assets.geometry(&block_state("end_portal", &[]));
    assert_eq!(faces.len(), 2);
    assert_eq!(faces[0].origin[1], 13. / 16.);
    assert_eq!(faces[1].origin[1], 6. / 16.);
    assert!(
        faces
            .iter()
            .all(|f| f.portal == 1 && f.across[1] == 0. && f.down[1] == 0.)
    );
    assert_eq!(assets.geometry(&block_state("end_gateway", &[])).len(), 6);
    let frame = assets.geometry(&block_state("end_portal_frame", &[("eye", "false")]));
    assert_eq!(frame.len(), 6);
    assert_eq!(frame[2].origin[1], faces[0].origin[1]);
    let ring = portal_ring(&assets);
    assert_eq!(ring.len(), 12 * 11 + 9 * 2);
    assert!(ring.iter().all(|f| f.uv[0] >= 0.));
    let pixels = assets.raster([128, 128], portal_view(128), ring.iter());
    check_stars(&pixels, 128);
}
fn portal_view(size: u32) -> axlauncher_render::structure::View {
    Camera {
        center: [0.5, 0.8125, 0.5],
        pitch: -0.86,
        yaw: -0.58,
        distance: 8.,
        ortho: true,
        ..Camera::default()
    }
    .view([size, size])
}
fn check_stars(pixels: &[u8], size: usize) {
    let mut bright = 0;
    let mut dark = 0;
    for (x, y) in
        (size * 2 / 5..size * 3 / 5).flat_map(|x| (size * 2 / 5..size * 3 / 5).map(move |y| (x, y)))
    {
        let [blue, green, red, alpha] = pixels.as_chunks::<4>().0[y * size + x];
        assert_eq!(alpha, 255);
        if blue < 24 && red < 10 {
            dark += 1;
        }
        if blue > 50 && green > red {
            bright += 1;
        }
    }
    assert!(dark > 100 && bright > 4, "{dark} dark, {bright} stars");
}
#[cfg(feature = "gpu-tests")]
#[test]
fn gpu_portal_draws_a_continuous_star_field() {
    use axlauncher_render::Viewport;
    assert!(Viewport::initialize_for_test());
    let assets = Assets::get().unwrap();
    let mut model = assets.gpu().unwrap();
    model.update(&portal_ring(&assets)).unwrap();
    let pixels = model
        .draw(&mut Viewport::default(), [512, 512], &portal_view(512), &[])
        .unwrap();
    check_stars(&pixels, 512);
}

fn assert_logs(doc: &Doc) {
    for x in 0..2 {
        let state = &doc.palette()[doc.block(0, [x, 0, 0]) as usize];
        assert_eq!(state.key(), "minecraft:oak_log[axis=z]");
    }
}
