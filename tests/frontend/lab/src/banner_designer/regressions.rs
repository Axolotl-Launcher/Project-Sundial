// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn import_confirm_enables_when_the_textarea_changes() -> gpui::Result<()> {
    let app = TestAppContext::single();
    let (mut window, view) = open_designer(&app)?;
    with_designer(&mut window, &view, |this, cx, window| {
        this.open_design(BannerDesign::new(DyeColor::White), cx);
        this.show_import(window, cx);
    });
    window.update(|window, cx| window.draw(cx).clear(cx));
    assert!(
        window
            .debug_bounds("banner-import-confirm-disabled")
            .is_some()
    );
    with_designer(&mut window, &view, |this, cx, window| {
        this.set_import_text_for_test("/give @p minecraft:blue_banner 1", window, cx);
    });
    window.update(|window, cx| window.draw(cx).clear(cx));
    assert!(window.debug_bounds("banner-import-confirm").is_some());
    app.quit();
    Ok(())
}

#[test]
fn json_export_offers_the_save_file_action() -> gpui::Result<()> {
    let directory = tempfile::tempdir()?;
    let root: DataRoot = DataDir::isolated(directory.path())?.into();
    std::fs::create_dir(root.workspace())?;
    let app = TestAppContext::single();
    let (mut window, view) = open_designer(&app)?;
    with_designer(&mut window, &view, |this, cx, window| {
        this.open(Some(root), cx);
        this.open_design(BannerDesign::new(DyeColor::Blue), cx);
        this.set_export(BannerExportFormat::Json, BannerGameVersion::Modern, cx);
        this.show_export(window, cx);
    });
    window.update(|window, cx| window.draw(cx).clear(cx));
    assert!(window.debug_bounds("banner-export-save").is_some());
    app.quit();
    Ok(())
}

#[test]
fn unchanged_layer_edit_keeps_history_and_redo() -> gpui::Result<()> {
    let app = TestAppContext::single();
    let (mut window, view) = open_designer(&app)?;
    with_designer(&mut window, &view, |this, cx, _| {
        this.open_design(BannerDesign::new(DyeColor::White), cx);
        this.apply_layer(BannerPattern::Border, DyeColor::Red, cx);
        this.apply_layer(BannerPattern::Circle, DyeColor::Blue, cx);
        this.undo(cx);
        let past = this.history.past.len();
        let future = this.history.future.len();
        this.editing_layer = Some(0);
        this.apply_layer(BannerPattern::Border, DyeColor::Red, cx);
        assert_eq!(this.history.past.len(), past);
        assert_eq!(this.history.future.len(), future);
    });
    app.quit();
    Ok(())
}

#[test]
fn loaded_state_without_preference_resets_export_choices() -> gpui::Result<()> {
    let app = TestAppContext::single();
    let (mut window, view) = open_designer(&app)?;
    with_designer(&mut window, &view, |this, cx, _| {
        this.set_export(BannerExportFormat::Data, BannerGameVersion::ItemNbt, cx);
        this.apply_loaded_state(
            axlauncher_core::desktop::banner_designer::BannerDesignerState::default(),
        );
        assert_eq!(this.export_format, BannerExportFormat::Give);
        assert_eq!(this.export_version, BannerGameVersion::Modern);
    });
    app.quit();
    Ok(())
}

#[test]
fn failed_load_stays_retryable_and_pending_writes_block_stale_reads() -> gpui::Result<()> {
    use axlauncher_core::desktop::banner_designer::BannerDesignerState;
    let directory = tempfile::tempdir()?;
    let root: DataRoot = DataDir::isolated(directory.path())?.into();
    let app = TestAppContext::single();
    let (mut window, view) = open_designer(&app)?;
    with_designer(&mut window, &view, |this, cx, _| {
        this.root = Some(root.clone());
        this.loaded_root = None;
        let epoch = this.load_epoch;
        let refused =
            axlauncher_core::desktop::banner_designer::BannerDesignerError::RefusedSchema {
                path: root.workspace().join("banner-designer.json"),
                found: 99,
            };
        this.recent_loaded(epoch, 0, root.clone(), Err(refused), cx);
        assert!(this.loaded_root.is_none());
        this.writes.pending.push_back((
            root.clone(),
            persist::PendingWrite::Export(ExportPreference {
                format: BannerExportFormat::Data,
                version: BannerGameVersion::ItemNbt,
            }),
        ));
        let mut state = BannerDesignerState::default();
        state.set_export(ExportPreference {
            format: BannerExportFormat::Give,
            version: BannerGameVersion::Modern,
        });
        this.export_format = BannerExportFormat::Data;
        this.export_version = BannerGameVersion::ItemNbt;
        let epoch = this.load_epoch;
        this.recent_loaded(epoch, 0, root, Ok(state), cx);
        assert_eq!(this.export_format, BannerExportFormat::Data);
        assert_eq!(this.export_version, BannerGameVersion::ItemNbt);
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
    for (locale, palette) in [
        ("en-US", Palette::Dark),
        ("en-US", Palette::Light),
        ("zh-CN", Palette::Dark),
        ("zh-CN", Palette::Light),
    ] {
        window.update(|_, cx| {
            set_interface_locale(locale, cx);
            palette.apply(cx);
        });
        check_designer_widths(&mut window);
    }
    app.quit();
    Ok(())
}

fn check_designer_widths(window: &mut VisualTestContext) {
    for (width, height) in [
        (640., 550.),
        (760., 640.),
        (1000., 720.),
        (1128., 720.),
        (1440., 800.),
    ] {
        window.simulate_resize(axlauncher_ui::size(
            axlauncher_ui::px(width),
            axlauncher_ui::px(height),
        ));
        window.update(|window, cx| {
            window.draw(cx).clear(cx);
        });
        let preview = window.debug_bounds("banner-preview").expect("preview area");
        let sidebar = window.debug_bounds("banner-sidebar").expect("sidebar");
        assert!(preview.left() >= axlauncher_ui::px(0.));
        assert!(sidebar.bottom() <= axlauncher_ui::px(height), "{sidebar:?}");
        assert!(preview.right() <= sidebar.left(), "{preview:?} {sidebar:?}");
        assert!(sidebar.right() <= axlauncher_ui::px(width), "{sidebar:?}");
        assert!(preview.size.width > axlauncher_ui::px(80.), "{preview:?}");
        assert!(sidebar.size.width >= axlauncher_ui::px(260.), "{sidebar:?}");
    }
}

#[test]
fn reopening_the_same_root_restores_released_icons() -> gpui::Result<()> {
    let directory = tempfile::tempdir()?;
    let root: DataRoot = DataDir::isolated(directory.path())?.into();
    let app = TestAppContext::single();
    let (mut window, view) = open_designer(&app)?;
    with_designer(&mut window, &view, |this, cx, _| {
        this.open(Some(root.clone()), cx)
    });
    window.run_until_parked();
    with_designer(&mut window, &view, |this, cx, _| {
        assert!(this.items.read(cx).icon("minecraft:red_dye").is_some());
        this.close(cx);
        assert!(this.items.read(cx).icon("minecraft:red_dye").is_none());
        this.open(Some(root), cx);
    });
    window.run_until_parked();
    with_designer(&mut window, &view, |this, cx, _| {
        assert!(this.items.read(cx).icon("minecraft:red_dye").is_some());
    });
    app.quit();
    Ok(())
}

#[test]
fn banner_export_works_before_workspace_creation_and_ignores_a_closed_picker() -> gpui::Result<()> {
    let directory = tempfile::tempdir()?;
    let root: DataRoot = DataDir::isolated(directory.path())?.into();
    let path = directory.path().join("design.json");
    let design = BannerDesign::new(DyeColor::Blue);
    let app = TestAppContext::single();
    let (mut window, view) = open_designer(&app)?;
    with_designer(&mut window, &view, |this, cx, window| {
        this.root = Some(root.clone());
        this.open_design(design.clone(), cx);
        this.export_format = BannerExportFormat::Json;
        this.show_export(window, cx);
    });
    let save = |window: &mut VisualTestContext| {
        window.update(|window, cx| window.draw(cx).clear(cx));
        let action = window
            .debug_bounds("banner-export-save")
            .expect("save action");
        window.simulate_click(action.center(), gpui::Modifiers::default());
        assert!(app.did_prompt_for_new_path());
    };
    assert!(!root.workspace().exists());
    save(&mut window);
    app.simulate_new_path_selection(|_| None);
    window.run_until_parked();
    app.read(|cx| assert!(!view.read(cx).export_failed));
    save(&mut window);
    app.simulate_new_path_selection(|_| Some(directory.path().to_owned()));
    window.run_until_parked();
    app.read(|cx| assert!(view.read(cx).export_failed));
    save(&mut window);
    app.simulate_new_path_selection(|_| Some(path.clone()));
    window.run_until_parked();
    assert_eq!(std::fs::read_to_string(&path)?, to_design_json(&design));
    app.read(|cx| assert!(!view.read(cx).export_failed));
    let late = directory.path().join("late.json");
    save(&mut window);
    with_designer(&mut window, &view, |this, cx, window| {
        window.close_dialog(cx);
        this.dialog_closed(cx);
    });
    app.simulate_new_path_selection(|_| Some(late.clone()));
    window.run_until_parked();
    assert!(!late.exists());
    app.quit();
    Ok(())
}

#[test]
fn banner_search_prompts_follow_the_locale_without_clearing_input() -> gpui::Result<()> {
    let app = TestAppContext::single();
    let (mut window, view) = open_designer(&app)?;
    with_designer(&mut window, &view, |this, cx, window| {
        this.layer_search
            .update(cx, |field, cx| field.set_value("circle", window, cx));
        for locale in ["zh-CN", "en-US"] {
            set_interface_locale(locale, cx);
            this.refresh_language(window, cx);
            assert_eq!(this.layer_search.read(cx).value().as_ref(), "circle");
            assert_eq!(
                this.layer_search
                    .read(cx)
                    .presentation()
                    .placeholder()
                    .as_ref(),
                tr(cx, "banner-designer.layer-editor.search")
            );
            assert_eq!(
                this.create_search
                    .read(cx)
                    .presentation()
                    .placeholder()
                    .as_ref(),
                tr(cx, "banner-designer.create.preset-search")
            );
        }
    });
    app.quit();
    Ok(())
}
