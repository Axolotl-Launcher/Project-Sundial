use super::{MinecraftCatalog, matching_versions};

#[test]
fn channels_and_search_keep_manifest_order_and_original_ids() {
    let catalog = MinecraftCatalog::new(
        "26.3".into(),
        [
            ("26.4-rc-1", "snapshot"),
            ("26.4-pre-2", "snapshot"),
            ("26.3", "release"),
            ("1.21.1", "release"),
            ("24w14a", "snapshot"),
            ("1.20.1", "release"),
            ("b1.7.3", "old_beta"),
        ]
        .into_iter()
        .map(|(id, kind)| (id.to_owned(), kind.to_owned())),
    );
    assert_eq!(
        matching_versions(&catalog, false, ""),
        ["26.3", "1.21.1", "1.20.1"]
    );
    assert_eq!(
        matching_versions(&catalog, true, ""),
        ["26.4-rc-1", "26.4-pre-2", "24w14a"]
    );
    assert_eq!(
        matching_versions(&catalog, false, " 1.2 "),
        ["1.21.1", "1.20.1"]
    );
    assert_eq!(matching_versions(&catalog, true, " W14A "), ["24w14a"]);
    assert!(matching_versions(&catalog, false, "24w").is_empty());
    assert!(matching_versions(&catalog, true, "1.21").is_empty());
}

#[test]
fn switching_metadata_sources_invalidates_versions_but_keeps_the_choice() -> gpui::Result<()> {
    use super::Catalog;
    use axlauncher_core::desktop::{
        bootstrap::load_startup_with_events,
        events::DesktopLifecycle,
        settings::{
            DownloadSource, SettingsClient, SettingsRequest, SettingsSnapshot, SourcePreference,
        },
    };
    use axlauncher_ui::{Palette, WindowOptions, kit};
    let root = crate::test_tempfile::tempdir()?;
    let data = axlauncher_storage::DataDir::isolated(root.path())?;
    let lifecycle = DesktopLifecycle::start()?;
    let (_, settings) = load_startup_with_events(data.clone(), &lifecycle.events());
    let reply = settings.unwrap().submit(SettingsRequest::DownloadSource(
        DownloadSource::MinecraftMetadata,
        SourcePreference::OfficialOnly,
    ));
    futures::executor::block_on(reply).unwrap();
    let saved = SettingsClient::load(&data).unwrap();
    let changed = SettingsSnapshot::download_options(Some(&saved));
    let app = gpui::TestAppContext::single();
    let events = lifecycle.events();
    let (_, discover) = axlauncher_ui::test_window!(&app, |cx| {
        Palette::Light.install(cx);
        kit::open_window(WindowOptions::default(), cx, move |window, cx| {
            crate::discover::tests::test_discover(events, window, cx)
        })
    })?;
    let menu = app.read(|cx| discover.read(cx).filters.versions.clone());
    app.update(|cx| {
        menu.update(cx, |menu, cx| {
            let catalog = MinecraftCatalog::new("1.21".into(), [("1.21".into(), "release".into())]);
            menu.selected = Some("1.21".into());
            menu.loaded(Ok(catalog), cx);
            menu.configure(SettingsSnapshot::download_options(None), cx);
            assert_eq!(menu.matches, ["1.21"]);
            menu.configure(changed, cx);
            assert!(matches!(menu.catalog, Catalog::Idle));
            assert!(menu.matches.is_empty() && menu.highlight.is_none());
            assert_eq!(menu.selected.as_deref(), Some("1.21"));
        });
    });
    app.quit();
    Ok(())
}
