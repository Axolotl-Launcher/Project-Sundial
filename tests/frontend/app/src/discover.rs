// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_ui::{
    App, ElementId, Palette, WindowOptions, accessibility_snapshots, kit, px, size,
};
use gpui::{TestAppContext, VisualTestContext};

use super::*;
use axlauncher_core::desktop::{events::DesktopLifecycle, settings::LauncherLanguage};

pub(super) fn pending_lookup(query: Query) -> PendingLookup {
    PendingLookup {
        query,
        _cancel: oneshot::channel().0,
    }
}

pub(super) fn empty_results(view: &Discover, cx: &mut App) -> Output {
    let batch = pagination::SearchBatch {
        items: Vec::new(),
        sources: Vec::new(),
        total: 0,
        offset: 0,
    };
    Output::Search {
        term: view.input.read(cx).value().to_string(),
        kind: view.kind(cx),
        order: view.order,
        pages: Box::new(pagination::Pages::new(batch, None)),
        images: view.renderer.cover_images(cx),
    }
}

#[test]
fn search_treats_even_fingerprints_and_project_ids_as_search_terms() -> gpui::Result<()> {
    let app = TestAppContext::single();
    let lifecycle = DesktopLifecycle::start()?;
    let __events_39 = lifecycle.events();
    let (handle, discover) = axlauncher_ui::test_window!(&app, |cx| {
        Palette::Dark.install(cx);
        kit::open_window(WindowOptions::default(), cx, move |window, cx| {
            test_discover(__events_39, window, cx)
        })
    })?;
    let mut window = VisualTestContext::from_window(handle, &app);
    window.update(|window, cx| {
        discover.update(cx, |view, cx| {
            view.set_scope(SearchScope::Only(Provider::CurseForge), window, cx);
        });
        let picker = discover.read(cx).kind_picker.clone();
        picker.update(cx, |picker, cx| {
            picker.set_selected_value(&ProjectKind::ResourcePack, window, cx);
        });
    });
    for input in [
        "",
        "  sodium  ",
        "4294967295",
        "1291977c6adf83781e8580c6bb7315e0322d7064",
    ] {
        window.update(|window, cx| {
            let field = discover.read(cx).input.clone();
            field.update(cx, |field, cx| field.set_value(input, window, cx));
            discover.update(cx, |view, cx| assert_search_terms(view, input, cx));
        });
    }
    app.quit();
    Ok(())
}

fn assert_search_terms(view: &mut Discover, input: &str, cx: &App) {
    for (order, _) in sort_options() {
        view.order = order;
        let Query::Search {
            scope,
            term,
            kind,
            order: selected,
            cursor,
            ..
        } = view.input_query(cx)
        else {
            panic!("expected a search query");
        };
        assert_eq!(term, input.trim());
        assert_eq!(scope, view.scope);
        assert_eq!(kind, ProjectKind::ResourcePack);
        assert_eq!(selected, order);
        assert!(cursor.is_none());
    }
}

#[test]
fn bbsmc_supports_only_modpacks() {
    let scope = SearchScope::Only(Provider::BbsMc);
    assert_eq!(
        ProjectKind::for_scope(scope).collect::<Vec<_>>(),
        [ProjectKind::Modpack]
    );
}

#[test]
fn content_type_picker_resets_a_curseforge_only_selection_on_modrinth() {
    let app = TestAppContext::single();
    let lifecycle = DesktopLifecycle::start().unwrap();
    let __events_106 = lifecycle.events();
    let (handle, discover) = axlauncher_ui::test_window!(&app, |cx| {
        kit::init(cx);
        kit::open_window(WindowOptions::default(), cx, move |window, cx| {
            test_discover(__events_106, window, cx)
        })
    })
    .unwrap();
    let mut window = VisualTestContext::from_window(handle, &app);
    window.update(|window, cx| {
        let view = discover.read(cx);
        assert_eq!(view.scope, SearchScope::Primary);
        assert_eq!(view.kind(cx), ProjectKind::Modpack);
        assert_eq!(view.order, SearchOrder::Automatic);
        discover.update(cx, |view, cx| {
            view.set_scope(SearchScope::Only(Provider::CurseForge), window, cx)
        });
        let picker = discover.read(cx).kind_picker.clone();
        picker.update(cx, |picker, cx| {
            picker.set_selected_value(&ProjectKind::World, window, cx);
        });
        assert_eq!(discover.read(cx).kind(cx), ProjectKind::World);
        discover.update(cx, |view, cx| {
            view.set_scope(SearchScope::Only(Provider::Modrinth), window, cx)
        });
        assert_eq!(
            picker.read(cx).selected_value(),
            Some(&ProjectKind::Modpack)
        );
        window.draw(cx).clear(cx);
    });
    app.quit();
}

struct DiscoverIcons {
    discover: Entity<Discover>,
    loaded: Vec<std::sync::Weak<axlauncher_ui::RenderImage>>,
}

impl axlauncher_ui::Render for DiscoverIcons {
    fn render(
        &mut self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> impl axlauncher_ui::IntoElement {
        let view = self.discover.read(cx);
        if let Some(Output::Search { images, .. }) = &view.output {
            self.loaded = [images.clone(), view.images.clone()]
                .into_iter()
                .filter_map(|cache| cache.load("https://example.org/icon.png", window, cx))
                .map(|image| std::sync::Arc::downgrade(&image))
                .collect();
        }
        axlauncher_ui::div()
    }
}

fn populate_icons(view: &mut Discover, cx: &mut Context<'_, Discover>) {
    view.renderer = ContentRenderer::new(|_| async {
        Ok(include_bytes!("../../../../frontend/ui/assets/loaders/fabric.png").to_vec())
    });
    view.images = view.renderer.cover_images(cx);
    let mut output = empty_results(view, cx);
    if let Output::Search { term, pages, .. } = &mut output {
        *term = "sodium".into();
        pages.append(
            pagination::SearchBatch {
                items: Vec::new(),
                sources: vec![(
                    Provider::Modrinth,
                    axlauncher_core::desktop::content_catalog::SourceStatus::Ok,
                )],
                total: 37,
                offset: 16,
            },
            None,
        );
    }
    view.output = Some(output);
}

fn verify_restored_search(view: &mut Discover, cx: &mut Context<'_, Discover>) {
    view.restore_catalog(cx);
    let Some(Output::Search { term, pages, .. }) = &view.output else {
        panic!("expected the stashed search");
    };
    assert_eq!(term, "sodium");
    assert_eq!(pages.number(), 2);
    assert_eq!(pages.result_count(), (16..16, 37));
    assert_eq!(pages.sources()[0].0, Provider::Modrinth);
}

#[test]
fn leaving_discover_drops_images_immediately_but_keeps_the_search_behind_a_project()
-> gpui::Result<()> {
    let app = TestAppContext::single();
    let lifecycle = DesktopLifecycle::start()?;
    let __events_201 = lifecycle.events();
    let (handle, probe) = axlauncher_ui::test_window!(&app, |cx| {
        kit::init(cx);
        Palette::Dark.install(cx);
        kit::open_window(WindowOptions::default(), cx, move |window, cx| {
            let discover = test_discover(__events_201, window, cx);
            discover.update(cx, populate_icons);
            cx.new(|_| DiscoverIcons {
                discover,
                loaded: Vec::new(),
            })
        })
    })?;
    let mut window = VisualTestContext::from_window(handle, &app);
    window.update(|window, cx| window.draw(cx).clear(cx));
    app.run_until_parked();
    window.update(|window, cx| window.draw(cx).clear(cx));
    let (discover, icons) = app.read(|cx| {
        let probe = probe.read(cx);
        (probe.discover.clone(), probe.loaded.clone())
    });
    assert_eq!(icons.len(), 2);
    let checkout_images = app.read(|cx| discover.read(cx).images.clone());
    app.update(|cx| discover.update(cx, Discover::leave_discover));
    app.run_until_parked();
    assert!(icons.iter().all(|icon| icon.upgrade().is_none()));
    window.update(|window, cx| discover.update(cx, |view, cx| view.browse(window, cx)));
    window.update(|window, cx| window.draw(cx).clear(cx));
    app.run_until_parked();
    window.update(|window, cx| window.draw(cx).clear(cx));
    let reloaded = app.read(|cx| probe.read(cx).loaded.clone());
    assert_eq!(reloaded.len(), 2);
    app.update(|cx| {
        discover.update(cx, |view, cx| {
            view.enter_full_page(preview::ProjectOrigin::Catalog, cx);
        });
    });
    assert!(reloaded[0].upgrade().is_none());
    assert!(reloaded[1].upgrade().is_some());
    app.update(|cx| discover.update(cx, Discover::leave_discover));
    app.run_until_parked();
    assert!(reloaded.iter().all(|icon| icon.upgrade().is_none()));
    drop(checkout_images);
    app.update(|cx| discover.update(cx, verify_restored_search));
    app.quit();
    Ok(())
}

#[test]
fn direct_project_links_preserve_search_when_leaving_discover() {
    let app = TestAppContext::single();
    let lifecycle = DesktopLifecycle::start().unwrap();
    let __events_253 = lifecycle.events();
    let (handle, discover) = axlauncher_ui::test_window!(&app, |cx| {
        kit::init(cx);
        Palette::Dark.install(cx);
        cx.set_reduce_motion(true);
        kit::open_window(WindowOptions::default(), cx, move |window, cx| {
            test_discover(__events_253, window, cx)
        })
    })
    .unwrap();
    let mut window = VisualTestContext::from_window(handle, &app);
    let scope = SearchScope::Only(Provider::CurseForge);
    window.update(|window, cx| {
        discover.update(cx, |view, cx| {
            view.set_scope(scope, window, cx);
            view.input
                .update(cx, |field, cx| field.set_value("sodium", window, cx));
            view.output = Some(empty_results(view, cx));
            let instance = InstanceId::from_profile("00000000-0000-0000-0000-000000000001");
            view.open_project(Provider::Modrinth, "first".into(), instance, window, cx);
            view.open_project(Provider::Modrinth, "second".into(), instance, window, cx);
            assert!(view.is_instance_project());
            assert!(view.output.is_none());
            assert_eq!(view.scope, scope);
            assert_eq!(view.input.read(cx).value().as_ref(), "sodium");
        });
        window.draw(cx).clear(cx);
    });
    window.update(|_, cx| discover.update(cx, Discover::leave_discover));
    app.read(|cx| {
        let view = discover.read(cx);
        assert!(view.stashed.is_none() && view.preview.is_none());
        assert!(matches!(&view.output, Some(Output::Search {term, ..}) if term == "sodium"));
        assert!(view.error.is_none());
        assert!(view.request.is_none());
    });
    app.quit();
}

#[test]
fn back_from_a_catalog_link_before_the_first_search_opens_the_catalog() -> gpui::Result<()> {
    let app = TestAppContext::single();
    let lifecycle = DesktopLifecycle::start()?;
    let __events_295 = lifecycle.events();
    let (handle, discover) = axlauncher_ui::test_window!(&app, |cx| {
        Palette::Dark.install(cx);
        cx.set_reduce_motion(true);
        kit::open_window(WindowOptions::default(), cx, move |window, cx| {
            test_discover(__events_295, window, cx)
        })
    })?;
    let mut window = VisualTestContext::from_window(handle, &app);
    window.update(|window, cx| {
        discover.update(cx, |view, cx| {
            view.open_project(Provider::Modrinth, "project".into(), None, window, cx);
            view.cancel_lookup();
            view.error = Some("Offline".into());
        });
        window.draw(cx).clear(cx);
        discover.update(cx, |view, cx| view.back_from_project(window, cx));
    });
    app.read(|cx| {
        let view = discover.read(cx);
        assert!(view.stashed.is_none() && view.preview.is_none());
        assert!(view.error.is_none());
        assert!(view.request.is_some() || matches!(view.output, Some(Output::Search { .. })));
        assert!(view.input.read(cx).value().is_empty());
    });
    app.quit();
    Ok(())
}

fn assert_toggle_applied(view: &Discover, target: SearchScope) {
    assert_eq!(view.scope, target);
    let sent = matches!(&view.request, Some(request) if matches!(&request.query, Query::Search { scope, .. } if *scope == target));
    assert!(sent || view.request.is_none() && matches!(view.output, Some(Output::Search { .. })));
}

#[test]
fn toggling_sources_updates_the_request_and_keeps_the_trigger_aligned() -> gpui::Result<()> {
    let app = TestAppContext::single();
    let lifecycle = DesktopLifecycle::start()?;
    let events = lifecycle.events();
    let (handle, discover) = axlauncher_ui::test_window!(&app, |cx| {
        Palette::Dark.install(cx);
        cx.set_reduce_motion(true);
        crate::i18n::set_language(LauncherLanguage::SimplifiedChinese, cx);
        kit::open_window(WindowOptions::default(), cx, move |window, cx| {
            test_discover(events, window, cx)
        })
    })?;
    let mut window = VisualTestContext::from_window(handle, &app);
    window.simulate_resize(size(px(840.), px(600.)));
    let trigger = |window: &mut VisualTestContext| {
        window.update(|window, cx| {
            window.draw(cx).clear(cx);
            let id = ElementId::from("catalog-source");
            let label = format!("来源 · {}", scope::scope_label(discover.read(cx).scope, cx));
            let nodes = accessibility_snapshots(window);
            let button = nodes.iter().find(|node| node.path().contains(&id)).unwrap();
            assert_eq!(button.label(), Some(label.as_str()));
            button.bounds()
        })
    };
    let bounds = trigger(&mut window);
    assert_eq!(bounds.size, size(px(88.), px(36.)));
    window.simulate_click(bounds.center(), gpui::Modifiers::default());
    for (provider, target) in [
        (Provider::CurseForge, SearchScope::Only(Provider::Modrinth)),
        (Provider::CurseForge, SearchScope::Primary),
        (Provider::BbsMc, SearchScope::Only(Provider::BbsMc)),
        (Provider::BbsMc, SearchScope::Primary),
    ] {
        let item = window.update(|window, cx| {
            window.draw(cx).clear(cx);
            let nodes = accessibility_snapshots(window);
            let items: Vec<_> = nodes
                .iter()
                .filter(|node| node.role() == Some(gpui::Role::CheckBox))
                .collect();
            assert_eq!(items.len(), 3);
            assert!(items.iter().all(|row| row.bounds().size.height == px(36.)));
            items
                .into_iter()
                .find(|row| row.label() == Some(provider_label(provider)))
                .unwrap()
                .bounds()
        });
        window.simulate_click(item.center(), gpui::Modifiers::default());
        app.read(|cx| assert_toggle_applied(discover.read(cx), target));
        assert_eq!(trigger(&mut window), bounds);
    }
    app.quit();
    Ok(())
}

pub(super) fn test_discover(
    events: DesktopEvents,
    window: &mut Window,
    cx: &mut axlauncher_ui::App,
) -> Entity<Discover> {
    cx.new(|cx| Discover::new(None, events, window, cx))
}
