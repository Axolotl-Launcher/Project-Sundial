use super::{InstanceAction, ProjectKind, Provider, ResultCommand, links::project_url, tr};

#[test]
fn result_commands_share_labels_and_availability_between_buttons_and_menus() {
    let app = gpui::TestAppContext::single();
    app.update(|cx| {
        for (command, key, expected) in [
            (
                ResultCommand::Pack { enabled: true },
                "content-cart.install",
                true,
            ),
            (
                ResultCommand::Pack { enabled: false },
                "content-cart.install",
                false,
            ),
            (
                ResultCommand::Instance(InstanceAction::Checking),
                "content-cart.checking-installed",
                false,
            ),
            (
                ResultCommand::Instance(InstanceAction::Installed),
                "content-cart.installed",
                false,
            ),
            (
                ResultCommand::Instance(InstanceAction::Retry),
                "content-cart.retry-installed",
                true,
            ),
            (
                ResultCommand::Instance(InstanceAction::Available { selected: true }),
                "discover.unpick",
                true,
            ),
            (
                ResultCommand::Instance(InstanceAction::Available { selected: false }),
                "content-cart.install",
                true,
            ),
            (ResultCommand::Download, "discover.download", true),
        ] {
            let (label, _, enabled) = command.appearance(cx);
            assert_eq!(label, tr(cx, key));
            assert_eq!(enabled, expected, "{key}");
        }
    });
    app.quit();
}

#[test]
fn result_links_use_the_projects_source_and_content_type() {
    for (provider, kind, expected) in [
        (
            Provider::Modrinth,
            ProjectKind::DataPack,
            "https://modrinth.com/datapack/example",
        ),
        (
            Provider::CurseForge,
            ProjectKind::ResourcePack,
            "https://www.curseforge.com/minecraft/texture-packs/example",
        ),
        (
            Provider::CurseForge,
            ProjectKind::Modpack,
            "https://www.curseforge.com/minecraft/modpacks/example",
        ),
        (
            Provider::BbsMc,
            ProjectKind::Modpack,
            "https://bbsmc.net/modpack/example",
        ),
    ] {
        let link = project_url(provider, &[kind], Some("example"), "id").unwrap();
        assert_eq!(link.as_str(), expected);
    }
}

#[test]
fn links_keep_untrusted_catalog_values_in_one_path_segment() {
    let kinds = [ProjectKind::Mod];
    let link = project_url(Provider::Modrinth, &kinds, Some("//other.test/#page"), "id").unwrap();
    assert_eq!(
        link.as_str(),
        "https://modrinth.com/mod/%2F%2Fother.test%2F%23page"
    );
    assert!(project_url(Provider::Modrinth, &kinds, Some(".."), "id").is_none());
    let fallback = project_url(Provider::Modrinth, &kinds, None, "id").unwrap();
    assert_eq!(fallback.as_str(), "https://modrinth.com/mod/id");
}
