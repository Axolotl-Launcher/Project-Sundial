// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use axlauncher_core::desktop::banner_designer::{
    BannerColorReplaceOptions, BannerDesign, BannerExportFormat, BannerGameVersion, BannerPattern,
    DyeColor, ExportPreference, parse_banner_text, to_design_json,
};
use axlauncher_storage::DataDir;
use axlauncher_ui::{Bounds, Palette, WindowExt, WindowOptions, kit, set_interface_locale};
use gpui::{TestAppContext, VisualTestContext};

type DialogOpener = fn(&mut BannerDesigner, &mut Window, &mut Context<'_, BannerDesigner>);

fn with_designer(
    window: &mut VisualTestContext,
    view: &Entity<BannerDesigner>,
    action: impl FnOnce(&mut BannerDesigner, &mut Context<'_, BannerDesigner>, &mut Window),
) {
    window.update(|window, cx| {
        view.update(cx, |this, cx| action(this, cx, window));
    });
}

impl BannerDesigner {
    fn set_import_text_for_test(
        &mut self,
        text: &str,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.import_text
            .update(cx, |input, cx| input.set_value(text, window, cx));
    }

    fn show_layer_editor_none(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.show_layer_editor(None, window, cx);
    }
}

fn open_designer(
    app: &TestAppContext,
) -> gpui::Result<(VisualTestContext, Entity<BannerDesigner>)> {
    let (handle, view) = axlauncher_ui::test_window!(app, |cx| {
        kit::init(cx);
        Palette::Dark.install(cx);
        set_interface_locale("en-US", cx);
        cx.set_reduce_motion(true);
        kit::open_window(WindowOptions::default(), cx, |window, cx| {
            cx.new(|cx| BannerDesigner::new(window, cx))
        })
    })?;
    Ok((VisualTestContext::from_window(handle, app), view))
}

fn open_three_layers(
    app: &TestAppContext,
) -> gpui::Result<(VisualTestContext, Entity<BannerDesigner>)> {
    let (mut window, view) = open_designer(app)?;
    with_designer(&mut window, &view, |this, cx, _| {
        this.open_design(BannerDesign::new(DyeColor::White), cx);
        this.apply_layer(BannerPattern::Border, DyeColor::Red, cx);
        this.apply_layer(BannerPattern::Circle, DyeColor::Blue, cx);
        this.apply_layer(BannerPattern::Flower, DyeColor::Green, cx);
    });
    window.update(|window, cx| {
        window.draw(cx).clear(cx);
    });
    Ok((window, view))
}

fn edit_sample(this: &mut BannerDesigner, cx: &mut Context<'_, BannerDesigner>) -> BannerDesign {
    this.open_design(BannerDesign::new(DyeColor::White), cx);
    this.apply_layer(BannerPattern::Border, DyeColor::Red, cx);
    this.apply_layer(BannerPattern::Circle, DyeColor::Blue, cx);
    assert_eq!(this.design.as_ref().unwrap().layers.len(), 2);
    assert_eq!(this.history.past.len(), 2);
    this.undo(cx);
    assert_eq!(this.design.as_ref().unwrap().layers.len(), 1);
    this.redo(cx);
    assert_eq!(this.design.as_ref().unwrap().layers.len(), 2);
    this.remove_layer(0, cx);
    assert_eq!(
        this.design.as_ref().unwrap().layers[0].pattern,
        BannerPattern::Circle
    );
    this.set_base_color(DyeColor::Black, cx);
    this.replace_colors(
        BannerColorReplaceOptions {
            colors: vec![DyeColor::Blue],
            target: DyeColor::Yellow,
            include_base: None,
        },
        cx,
    );
    let design = this.design.as_ref().unwrap();
    assert_eq!(design.base_color, DyeColor::Black);
    assert_eq!(design.layers[0].color, DyeColor::Yellow);
    this.apply_layer(BannerPattern::Flower, DyeColor::Green, cx);
    this.drag = Some(LayerDrag {
        from: 0,
        target: 1,
        offset: axlauncher_ui::point(axlauncher_ui::px(0.), axlauncher_ui::px(0.)),
        pointer: axlauncher_ui::point(axlauncher_ui::px(0.), axlauncher_ui::px(0.)),
    });
    this.end_layer_drag(cx);
    let layers = &this.design.as_ref().unwrap().layers;
    assert_eq!(layers[0].pattern, BannerPattern::Flower);
    assert_eq!(layers[1].pattern, BannerPattern::Circle);
    this.design.clone().unwrap()
}

#[test]
fn editing_layers_history_and_recent_designs_round_trip() -> gpui::Result<()> {
    let directory = tempfile::tempdir()?;
    let root: DataRoot = DataDir::isolated(directory.path())?.into();
    let app = TestAppContext::single();
    let (mut window, view) = open_designer(&app)?;
    let mut edited = None;
    with_designer(&mut window, &view, |this, cx, _| {
        this.open(Some(root.clone()), cx);
        let design = edit_sample(this, cx);
        this.exit_editor(cx);
        assert!(this.design.is_none());
        assert_eq!(this.recent.len(), 1);
        assert_eq!(this.recent[0].design, design);
        edited = Some(design);
    });
    let edited = edited.expect("edited design");
    window.run_until_parked();
    let saved = app.read(|cx| view.read(cx).recent[0].design.clone());
    let persisted = app.read(|_| {
        axlauncher_core::desktop::banner_designer::load(&root).expect("persisted document")
    });
    assert_eq!(persisted.recent.len(), 1);
    assert_eq!(persisted.recent[0].design, saved);
    assert_eq!(saved, edited);
    with_designer(&mut window, &view, |this, cx, _| {
        this.open_recent(0, cx);
        assert_eq!(this.design.as_ref(), Some(&saved));
        this.close(cx);
        assert!(this.design.is_none());
        assert_eq!(this.recent.len(), 1);
    });
    app.quit();
    Ok(())
}

#[test]
fn editor_layout_keeps_preview_and_sidebar_inside_the_window() -> gpui::Result<()> {
    let app = TestAppContext::single();
    let (mut window, view) = open_designer(&app)?;
    with_designer(&mut window, &view, |this, cx, _| {
        this.open_design(BannerDesign::new(DyeColor::Red), cx);
        this.apply_layer(BannerPattern::Border, DyeColor::White, cx);
        this.apply_layer(BannerPattern::Circle, DyeColor::Black, cx);
    });
    for width in [760., 1000., 1440.] {
        window.simulate_resize(axlauncher_ui::size(
            axlauncher_ui::px(width),
            axlauncher_ui::px(800.),
        ));
        window.update(|window, cx| {
            window.draw(cx).clear(cx);
        });
        let preview = window.debug_bounds("banner-preview").expect("preview area");
        let sidebar = window.debug_bounds("banner-sidebar").expect("sidebar");
        assert!(preview.right() <= sidebar.left(), "{preview:?} {sidebar:?}");
        assert!(sidebar.right() <= axlauncher_ui::px(width), "{sidebar:?}");
        assert!(preview.size.width > axlauncher_ui::px(80.), "{preview:?}");
        assert!(sidebar.size.width >= axlauncher_ui::px(260.), "{sidebar:?}");
    }
    app.quit();
    Ok(())
}

fn layer_bounds(
    app: &TestAppContext,
    view: &Entity<BannerDesigner>,
) -> Bounds<axlauncher_ui::Pixels> {
    app.read(|cx| view.read(cx).layer_bounds.get())
}

fn start_drag_to_slot_two(
    window: &mut VisualTestContext,
    view: &Entity<BannerDesigner>,
    bounds: Bounds<axlauncher_ui::Pixels>,
) {
    let start = axlauncher_ui::point(
        bounds.origin.x + axlauncher_ui::px(60.),
        bounds.origin.y + axlauncher_ui::px(40.),
    );
    let target = axlauncher_ui::point(
        bounds.origin.x + axlauncher_ui::px(60.),
        bounds.origin.y + axlauncher_ui::px(2.4 * 104.),
    );
    with_designer(window, view, |this, cx, window| {
        this.start_layer_drag(0, start, cx);
        this.drag_layer(
            &gpui::MouseMoveEvent {
                position: target,
                pressed_button: Some(MouseButton::Left),
                modifiers: gpui::Modifiers::default(),
            },
            window,
            cx,
        );
        assert_eq!(this.drag.expect("dragging").target, 2);
    });
    window.update(|window, cx| {
        window.draw(cx).clear(cx);
    });
}

#[test]
fn layer_drag_shows_a_floating_ghost_and_drop_placeholder() -> gpui::Result<()> {
    let app = TestAppContext::single();
    let (mut window, view) = open_three_layers(&app)?;
    let bounds = layer_bounds(&app, &view);
    let sidebar = window.debug_bounds("banner-sidebar").expect("sidebar");
    start_drag_to_slot_two(&mut window, &view, bounds);
    let ghost = window
        .debug_bounds("banner-drag-ghost")
        .expect("floating ghost");
    let placeholder = window
        .debug_bounds("banner-drop-placeholder")
        .expect("drop placeholder");
    assert_eq!(
        ghost.size.width,
        sidebar.size.width - axlauncher_ui::px(26.)
    );
    assert!(
        (ghost.left() - (bounds.origin.x + axlauncher_ui::px(12.))).abs() <= axlauncher_ui::px(1.),
        "ghost keeps the grab offset: {ghost:?} {bounds:?}"
    );
    let expected_top = bounds.origin.y + axlauncher_ui::px(2. * 104.);
    assert!(
        (placeholder.top() - expected_top).abs() <= axlauncher_ui::px(1.),
        "placeholder sits at the drop slot: {placeholder:?} expected top {expected_top:?}"
    );
    assert_eq!(placeholder.size.height, axlauncher_ui::px(96.));
    app.quit();
    Ok(())
}

#[test]
fn layer_drop_reorders_layers_and_clears_the_drag_preview() -> gpui::Result<()> {
    let app = TestAppContext::single();
    let (mut window, view) = open_three_layers(&app)?;
    let bounds = layer_bounds(&app, &view);
    start_drag_to_slot_two(&mut window, &view, bounds);
    with_designer(&mut window, &view, |this, cx, _| {
        this.end_layer_drag(cx);
        assert!(this.drag.is_none());
        let patterns = this
            .design
            .as_ref()
            .unwrap()
            .layers
            .iter()
            .map(|layer| layer.pattern)
            .collect::<Vec<_>>();
        assert_eq!(
            patterns,
            vec![
                BannerPattern::Flower,
                BannerPattern::Border,
                BannerPattern::Circle
            ]
        );
    });
    window.update(|window, cx| {
        window.draw(cx).clear(cx);
    });
    assert!(window.debug_bounds("banner-drag-ghost").is_none());
    assert!(window.debug_bounds("banner-drop-placeholder").is_none());
    app.quit();
    Ok(())
}

fn render_and_close_dialog(
    window: &mut VisualTestContext,
    view: &Entity<BannerDesigner>,
    open: DialogOpener,
) {
    with_designer(window, view, |this, cx, window| {
        this.open_design(BannerDesign::new(DyeColor::White), cx);
        open(this, window, cx);
        assert!(this.dialog.is_some());
    });
    window.update(|window, cx| {
        window.draw(cx).clear(cx);
    });
    with_designer(window, view, |this, cx, window| {
        window.close_dialog(cx);
        this.dialog_closed(cx);
        assert!(this.dialog.is_none());
    });
}

#[test]
fn dialogs_render_and_import_submits_parsed_designs() -> gpui::Result<()> {
    let app = TestAppContext::single();
    let (mut window, view) = open_designer(&app)?;
    let opens: [DialogOpener; 6] = [
        BannerDesigner::show_base_color,
        BannerDesigner::show_replace_colors,
        BannerDesigner::show_export,
        BannerDesigner::show_import,
        BannerDesigner::show_create,
        BannerDesigner::show_layer_editor_none,
    ];
    for open in opens {
        render_and_close_dialog(&mut window, &view, open);
    }
    with_designer(&mut window, &view, |this, cx, _| {
        this.open_design(BannerDesign::new(DyeColor::Red), cx);
        this.apply_layer(BannerPattern::Border, DyeColor::White, cx);
    });
    for open in [
        BannerDesigner::show_replace_colors,
        BannerDesigner::show_layer_editor_none,
    ] {
        render_and_close_dialog(&mut window, &view, open);
    }
    with_designer(&mut window, &view, |this, cx, window| {
        this.show_import(window, cx);
        let text = to_design_json(&BannerDesign::new(DyeColor::Green));
        this.set_import_text_for_test(&text, window, cx);
        this.submit_import(window, cx);
        assert_eq!(this.design, Some(BannerDesign::new(DyeColor::Green)));
        assert!(this.dialog.is_none());
    });
    with_designer(&mut window, &view, |this, cx, window| {
        this.show_import(window, cx);
        this.set_import_text_for_test("/give @p minecraft:diamond 1", window, cx);
        this.submit_import(window, cx);
        assert!(matches!(this.import_error, Some(ImportMessage::Parse(_))));
        window.close_dialog(cx);
        this.dialog_closed(cx);
    });
    let parsed = parse_banner_text("/give @p minecraft:blue_banner 1").unwrap();
    assert_eq!(parsed, BannerDesign::new(DyeColor::Blue));
    app.quit();
    Ok(())
}

#[test]
fn export_preference_updates_and_persists_without_a_root() -> gpui::Result<()> {
    let app = TestAppContext::single();
    let (mut window, view) = open_designer(&app)?;
    with_designer(&mut window, &view, |this, cx, _| {
        this.set_export(BannerExportFormat::Data, BannerGameVersion::ItemNbt, cx);
        assert_eq!(this.export_format, BannerExportFormat::Data);
        assert_eq!(this.export_version, BannerGameVersion::ItemNbt);
        assert!(!this.export_failed);
    });
    app.quit();
    Ok(())
}

#[test]
fn shared_item_icons_cover_dyes_banners_and_pattern_items() {
    let directory = tempfile::tempdir().unwrap();
    let root: DataRoot = axlauncher_storage::DataDir::isolated(directory.path())
        .unwrap()
        .into();
    let icons = super::icons::ItemIcons::load(&root).unwrap();
    assert!(icons.icon("minecraft:red_dye").is_some());
    assert!(icons.icon("minecraft:blue_banner").is_some());
    assert!(icons.icon("minecraft:creeper_banner_pattern").is_some());
    assert!(icons.icon("minecraft:not_a_real_item").is_none());
}

mod regressions;
