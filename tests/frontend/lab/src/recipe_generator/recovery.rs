// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use std::path::PathBuf;

fn open_with_document(content: &str) -> gpui::Result<(tempfile::TempDir, PathBuf, DataRoot)> {
    let directory = tempfile::tempdir()?;
    let data = axlauncher_storage::DataDir::isolated(directory.path())?;
    let path = data.document(axlauncher_storage::Document::RecipeGenerator);
    std::fs::create_dir_all(path.parent().unwrap())?;
    std::fs::write(&path, content)?;
    Ok((directory, path, data.into()))
}

#[test]
fn a_damaged_project_document_offers_and_saves_a_new_project() -> gpui::Result<()> {
    let (_directory, _path, root) =
        open_with_document(r#"{"schema_version":1,"project":{"version":2}}"#)?;
    let (app, mut window, view) = open_tool()?;
    window.update(|_, cx| view.update(cx, |this, cx| this.open(Some(root.clone()), cx)));
    window.run_until_parked();
    app.read(|cx| {
        let tool = view.read(cx);
        assert!(tool.can_reset);
        assert_eq!(
            tool.error.as_deref(),
            Some(tr(cx, "recipe-generator.error.invalid-project"))
        );
    });
    window.update(|_, cx| view.update(cx, |this, cx| this.reset_project(cx)));
    window.run_until_parked();
    app.read(|cx| {
        let tool = view.read(cx);
        assert!(!tool.can_reset);
        assert!(tool.error.is_none());
    });
    let saved = app
        .read(|_| axlauncher_core::desktop::recipe_generator::load(&root).expect("saved project"));
    app.read(|cx| assert_eq!(saved, view.read(cx).project));
    app.quit();
    Ok(())
}

#[test]
fn a_newer_project_schema_is_reported_without_offering_a_reset() -> gpui::Result<()> {
    let content = r#"{"schema_version":1,"project":{"version":3}}"#;
    let (app, mut window, view) = open_tool()?;
    let (_directory, path, root) = open_with_document(content)?;
    window.update(|_, cx| view.update(cx, |this, cx| this.open(Some(root), cx)));
    window.run_until_parked();
    app.read(|cx| {
        let tool = view.read(cx);
        assert!(!tool.can_reset);
        assert_eq!(
            tool.error.as_deref(),
            Some(tr(cx, "recipe-generator.error.unsupported-schema"))
        );
    });
    window.update(|_, cx| view.update(cx, |this, cx| this.reset_project(cx)));
    window.run_until_parked();
    assert_eq!(std::fs::read_to_string(path)?, content);
    app.quit();
    Ok(())
}
