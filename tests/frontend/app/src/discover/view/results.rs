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

struct CatalogRows;

impl gpui::Render for CatalogRows {
    fn render(
        &mut self,
        _: &mut gpui::Window,
        cx: &mut gpui::Context<'_, Self>,
    ) -> impl gpui::IntoElement {
        use axlauncher_ui::prelude::*;
        let rows = ["优化", "A very long category name", "实用"]
            .into_iter()
            .enumerate()
            .map(|(i, label)| {
                let chip = super::category_chip(("chip", i).into(), label.into(), cx);
                super::catalog_row(("row", i), (i, 3), false, cx)
                    .child(super::category_column().child(chip))
                    .into_any_element()
            })
            .collect();
        super::super::list::list_surface(rows, cx)
    }
}

#[test]
fn catalog_stripes_round_only_outer_edges_and_chips_fit_their_text() -> gpui::Result<()> {
    use axlauncher_ui::{AppContext, Palette, WindowOptions, kit, px, size};
    let app = gpui::TestAppContext::single();
    let (handle, _) = axlauncher_ui::test_window!(&app, |cx| {
        kit::init(cx);
        kit::open_window(WindowOptions::default(), cx, |_, cx| {
            cx.new(|_| CatalogRows)
        })
    })?;
    let mut test = gpui::VisualTestContext::from_window(handle, &app);
    test.simulate_resize(size(px(1200.), px(400.)));
    for palette in [Palette::Dark, Palette::Light] {
        test.update(|window, cx| {
            palette.install(cx);
            window.refresh();
            window.draw(cx).clear(cx);
            check_catalog_rows(window);
        });
    }
    app.quit();
    Ok(())
}

fn check_catalog_rows(window: &gpui::Window) {
    let scale = window.scale_factor();
    let quads = window
        .painted_quads()
        .into_iter()
        .filter(|q| q.content_mask.bounds.contains(&q.bounds.origin))
        .collect::<Vec<_>>();
    let rows = quads
        .iter()
        .filter(|q| {
            q.bounds.size.width.as_f32() == 1200. * scale
                && q.bounds.size.height.as_f32() < 120. * scale
        })
        .collect::<Vec<_>>();
    assert_eq!(
        rows.len(),
        3,
        "{:?}",
        rows.iter().map(|q| q.bounds).collect::<Vec<_>>()
    );
    let colors = rows
        .iter()
        .map(|q| q.background.as_solid().unwrap().l)
        .collect::<Vec<_>>();
    assert!((colors[0] - colors[1]).abs() > 0.03);
    assert_eq!(colors[0], colors[2]);
    for (i, row) in rows.iter().enumerate() {
        assert_eq!(row.corner_radii.top_left.as_f32() > 0., i == 0);
        assert_eq!(row.corner_radii.bottom_right.as_f32() > 0., i == 2);
    }
    let widths = quads
        .iter()
        .filter(|q| q.bounds.size.height.as_f32() == 23. * scale)
        .map(|q| q.bounds.size.width.as_f32() / scale)
        .collect::<Vec<_>>();
    assert_eq!(widths.len(), 3);
    assert!(widths[0] < widths[1] && widths[1] <= 96., "{widths:?}");
}
