// SPDX-FileCopyrightText: 2026 Axolotl Team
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
