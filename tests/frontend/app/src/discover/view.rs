// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_ui::{Element, RenderOnce, WindowOptions, kit, size};
use gpui::{Entity, TestAppContext, VisualTestContext};

use super::*;
use axlauncher_core::desktop::content_catalog::SkipReason;
use axlauncher_core::desktop::events::DesktopLifecycle;
use std::{cell::Cell, rc::Rc, time::Duration};

// Count submissions without polling a live catalog request.
struct CatalogSubmissions(Rc<Cell<usize>>);

impl futures::task::LocalSpawn for CatalogSubmissions {
    fn spawn_local_obj(
        &self,
        _: futures::task::LocalFutureObj<'static, ()>,
    ) -> Result<(), futures::task::SpawnError> {
        self.0.set(self.0.get() + 1);
        Ok(())
    }
}

fn count_searches(discover: &Entity<Discover>, window: &mut VisualTestContext) -> Rc<Cell<usize>> {
    let count = Rc::new(Cell::new(0));
    discover.update(window, |view, _| {
        view.scheduler =
            axlauncher_scheduler::FrontendScheduler::new(CatalogSubmissions(count.clone()));
    });
    count
}

#[test]
fn overflow_allows_two_consecutive_category_choices() -> gpui::Result<()> {
    use axlauncher_core::desktop::content_catalog::ProjectKind;
    let lifecycle = DesktopLifecycle::start()?;
    let app = TestAppContext::single();
    let __events_39 = lifecycle.events();
    let (handle, discover) = axlauncher_ui::test_window!(&app, |cx| {
        axlauncher_ui::Palette::Dark.install(cx);
        cx.set_reduce_motion(true);
        kit::open_window(WindowOptions::default(), cx, move |window, cx| {
            super::super::tests::test_discover(__events_39, window, cx)
        })
    })?;
    let mut window = VisualTestContext::from_window(handle, &app);
    let submissions = count_searches(&discover, &mut window);
    window.simulate_resize(size(px(800.), px(720.)));
    for kind in [ProjectKind::Plugin, ProjectKind::World] {
        let more = window.update(|window, cx| {
            window.draw(cx).clear(cx);
            let id = ElementId::from("catalog-kind-more");
            axlauncher_ui::accessibility_snapshots(window)
                .into_iter()
                .find(|node| node.path().last() == Some(&id))
                .expect("persistent overflow trigger")
                .bounds()
        });
        window.simulate_click(more.center(), gpui::Modifiers::default());
        let item = window.update(|window, cx| {
            window.draw(cx).clear(cx);
            let label = super::super::project_labels::kind_label(kind, cx);
            axlauncher_ui::accessibility_snapshots(window)
                .into_iter()
                .filter(|node| node.role() == Some(gpui::Role::MenuItem))
                .find(|node| node.label() == Some(label))
                .expect("category in the overflow menu")
                .bounds()
        });
        window.simulate_click(item.center(), gpui::Modifiers::default());
        app.read(|cx| assert_eq!(discover.read(cx).kind(cx), kind));
    }
    assert_eq!(submissions.get(), 2);
    app.quit();
    Ok(())
}

#[test]
fn list_loading_rows_slide_with_the_kind_then_fade_in_place() -> gpui::Result<()> {
    use super::super::presentation::ResultLayout;
    use axlauncher_core::desktop::content_catalog::ProjectKind;
    let app = TestAppContext::single();
    let lifecycle = DesktopLifecycle::start()?;
    let __events_84 = lifecycle.events();
    let (handle, discover) = axlauncher_ui::test_window!(&app, |cx| {
        axlauncher_ui::Palette::Dark.install(cx);
        cx.set_reduce_motion(false);
        kit::open_window(WindowOptions::default(), cx, move |window, cx| {
            super::super::tests::test_discover(__events_84, window, cx)
        })
    })?;
    let mut window = VisualTestContext::from_window(handle, &app);
    let clock = app.executor();
    window.update(|_, cx| {
        discover.update(cx, |view, cx| {
            view.set_layout(ResultLayout::List, cx);
            view.request = Some(super::super::tests::pending_lookup(view.input_query(cx)));
            cx.notify();
        });
    });
    let (start, top, alpha) = loading_row(&mut window).expect("full-width list skeleton");
    assert_eq!(start, window.update(|w, _| PageLayout::new(w).inset()));
    assert_eq!(alpha, 1.);
    #[cfg(debug_assertions)]
    assert_inline_status(&mut window, top);
    window.update(|window, cx| {
        let picker = discover.read(cx).kind_picker.clone();
        picker.update(cx, |picker, cx| {
            picker.set_selected_value(&ProjectKind::Mod, window, cx);
        });
        discover.update(cx, |_, cx| cx.notify());
    });
    assert!(loading_row(&mut window).expect("incoming category").0 > start);
    clock.advance_clock(Duration::from_millis(300));
    assert_eq!(loading_row(&mut window), Some((start, top, alpha)));
    window.update(|_, cx| {
        discover.update(cx, |view, cx| {
            view.request = None;
            view.output = Some(super::super::tests::empty_results(view, cx));
            cx.notify();
        });
    });
    loading_row(&mut window).expect("skeleton still mounted at the handoff");
    clock.advance_clock(motion::SWAP_DURATION / 2);
    let (_, y, opacity) = loading_row(&mut window).expect("fading row");
    assert_eq!(y, top);
    assert!(opacity > 0. && opacity < alpha);
    clock.advance_clock(motion::SWAP_DURATION);
    assert!(loading_row(&mut window).is_none());
    app.quit();
    Ok(())
}

#[cfg(debug_assertions)]
fn assert_inline_status(window: &mut VisualTestContext, top: gpui::Pixels) {
    let status = window
        .debug_bounds("catalog-result-status")
        .expect("inline status");
    let cancel = window.update(|window, _| {
        let id = ElementId::from("catalog-cancel");
        axlauncher_ui::accessibility_snapshots(window)
            .into_iter()
            .find(|node| node.path().contains(&id))
            .expect("cancel button")
            .bounds()
    });
    assert!(status.top() >= cancel.top() && status.bottom() <= cancel.bottom());
    assert!(status.bottom() < top);
}

fn loading_row(window: &mut VisualTestContext) -> Option<(gpui::Pixels, gpui::Pixels, f32)> {
    window.update(|window, cx| {
        window.draw(cx).clear(cx);
        let width = window.viewport_size().width - PageLayout::new(window).inset() * 2.;
        window.painted_quads().into_iter().find_map(|quad| {
            let bounds = quad.bounds.map(|p| px(p.as_f32() / window.scale_factor()));
            let alpha = quad.background.as_solid()?.a;
            (bounds.size == size(width, super::super::presentation::LIST_ROW_HEIGHT)).then_some((
                bounds.left(),
                bounds.top(),
                alpha,
            ))
        })
    })
}

#[test]
fn grid_loading_cards_place_the_badge_and_action_across_the_cover() -> gpui::Result<()> {
    let app = TestAppContext::single();
    let lifecycle = DesktopLifecycle::start()?;
    let __events_170 = lifecycle.events();
    let (handle, discover) = axlauncher_ui::test_window!(&app, |cx| {
        axlauncher_ui::Palette::Dark.install(cx);
        cx.set_reduce_motion(true);
        kit::open_window(WindowOptions::default(), cx, move |window, cx| {
            super::super::tests::test_discover(__events_170, window, cx)
        })
    })?;
    let mut window = VisualTestContext::from_window(handle, &app);
    window.simulate_resize(size(px(1024.), px(820.)));
    let quads = window.update(|window, cx| {
        discover.update(cx, |view, cx| {
            view.request = Some(super::super::tests::pending_lookup(view.input_query(cx)));
            cx.notify();
        });
        // The grid takes its first column count from the available width.
        window.draw(cx).clear(cx);
        window.draw(cx).clear(cx);
        let mut painted = window.painted_quads();
        painted.dedup_by(|a, b| a.bounds == b.bounds);
        painted
            .into_iter()
            .map(|quad| quad.bounds.map(|v| px(v.as_f32() / window.scale_factor())))
            .collect::<Vec<_>>()
    });
    let cover = quads
        .iter()
        .find(|b| b.size.height == px(158.))
        .expect("cover");
    let across = |w, h| {
        quads
            .iter()
            .find(|b| {
                b.size == size(px(w), px(h))
                    && b.top() < cover.bottom()
                    && b.bottom() > cover.bottom()
            })
            .copied()
            .expect("overlapping placeholder")
    };
    let badge = across(60., 60.);
    let action = across(94., 36.);
    assert!(badge.left() > cover.left() && badge.right() < action.left());
    assert!(action.right() < cover.right());
    let text = quads.iter().filter(|b| {
        b.left() >= cover.left()
            && b.right() <= cover.right()
            && b.top() > badge.bottom()
            && b.bottom() <= cover.bottom() + px(120.)
    });
    assert!(text.clone().any(|b| b.size.height == px(16.)));
    assert_eq!(text.filter(|b| b.size.height == px(12.)).count(), 4);
    app.quit();
    Ok(())
}

#[test]
fn separate_metadata_labels_have_distinct_accessibility_ids() {
    let app = TestAppContext::single();
    let lifecycle = DesktopLifecycle::start().unwrap();
    let __events_228 = lifecycle.events();
    let (handle, _) = axlauncher_ui::test_window!(&app, |cx| {
        kit::init(cx);
        kit::open_window(WindowOptions::default(), cx, move |window, cx| {
            super::super::tests::test_discover(__events_228, window, cx)
        })
    })
    .unwrap();
    let mut window = VisualTestContext::from_window(handle, &app);
    window.update(|window, cx| {
        let identity = muted("modrinth · sodium", cx)
            .render(window, cx)
            .into_element()
            .id();
        let summary = muted("Rendering optimization", cx)
            .render(window, cx)
            .into_element()
            .id();
        assert!(identity.is_some() && summary.is_some());
        assert_ne!(identity, summary);

        assert_ne!(file_id("client.jar", 0), file_id("server.jar", 0));
        assert_ne!(file_id("client.jar", 0), file_id("client.jar", 1));
        let failed = Discover::source_notice(
            Provider::Modrinth,
            &SourceStatus::Failed("Offline.".into()),
            cx,
        )
        .unwrap()
        .render(window, cx)
        .into_element()
        .id();
        let skipped = Discover::source_notice(
            Provider::CurseForge,
            &SourceStatus::Skipped(SkipReason::MissingApiKey),
            cx,
        )
        .unwrap()
        .render(window, cx)
        .into_element()
        .id();
        assert_eq!(
            failed,
            Some(ElementId::from((
                ElementId::from("discover-source-notice"),
                "Modrinth"
            )))
        );
        assert_eq!(
            skipped,
            Some(ElementId::from((
                ElementId::from("discover-source-notice"),
                "CurseForge"
            )))
        );
        assert!(Discover::source_notice(Provider::BbsMc, &SourceStatus::Ok, cx).is_none());
    });
    app.quit();
}

#[test]
fn unbound_browsing_offers_the_target_and_layouts_without_a_capsule() {
    use axlauncher_core::desktop::{content_catalog::ProjectKind, settings::LauncherLanguage};
    use axlauncher_ui::Palette;

    let lifecycle = DesktopLifecycle::start().unwrap();
    let app = TestAppContext::single();
    let __events_294 = lifecycle.events();
    let (handle, discover) = axlauncher_ui::test_window!(&app, |cx| {
        kit::init(cx);
        Palette::Dark.install(cx);
        kit::open_window(WindowOptions::default(), cx, move |window, cx| {
            super::super::tests::test_discover(__events_294, window, cx)
        })
    })
    .unwrap();
    let mut window = VisualTestContext::from_window(handle, &app);
    window.update(|window, cx| {
        assert_catalog_surface(window, cx);
        discover.update(cx, |view, cx| {
            view.select_kind(ProjectKind::Mod, window, cx);
            assert_eq!(view.kind(cx), ProjectKind::Mod);
            view.set_layout(super::super::presentation::ResultLayout::List, cx);
            assert!(view.presentation.layout() == super::super::presentation::ResultLayout::List);
        });
        assert_catalog_surface(window, cx);
    });
    let modes = [
        (Palette::Dark, LauncherLanguage::English),
        (Palette::Light, LauncherLanguage::SimplifiedChinese),
    ];
    for (palette, language) in modes {
        window.simulate_resize(size(px(638.), px(516.)));
        window.update(|window, cx| {
            palette.install(cx);
            crate::i18n::set_language(language, cx);
            assert_catalog_surface(window, cx);
        });
    }
    app.quit();
}

fn assert_catalog_surface(window: &mut Window, cx: &mut App) {
    window.draw(cx).clear(cx);
    let snapshots = axlauncher_ui::accessibility_snapshots(window);
    let bound = |id: &str| {
        let id = ElementId::from(id.to_owned());
        snapshots
            .iter()
            .find(|entry| entry.path().contains(&id))
            .map(|entry| entry.bounds())
    };
    let target = bound("discover-target").unwrap();
    let layout = bound("discover-layout").unwrap();
    assert!(bound("catalog-mode").is_none());
    assert!(bound("catalog-sort").is_some());
    assert!(target.right() <= window.viewport_size().width - PageLayout::new(window).inset());
    for kind in [
        "modpack",
        "mod",
        "resource-pack",
        "shader",
        "data-pack",
        "more",
    ] {
        let kind = bound(&format!("catalog-kind-{kind}")).unwrap();
        assert!(kind.right() <= layout.left());
        assert!(kind.bottom() <= target.top());
    }
    // Without an instance there is nothing to install, so no capsule.
    assert!(bound("content-cart-review-pending").is_none());
    assert!(bound("modpack-panel-install").is_none());
}

#[test]
fn slash_focuses_search_and_typing_waits_for_enter() {
    let lifecycle = DesktopLifecycle::start().unwrap();
    let app = TestAppContext::single();
    let __events_364 = lifecycle.events();
    let (handle, discover) = axlauncher_ui::test_window!(&app, |cx| {
        kit::init(cx);
        kit::open_window(WindowOptions::default(), cx, move |window, cx| {
            super::super::tests::test_discover(__events_364, window, cx)
        })
    })
    .unwrap();
    let mut window = VisualTestContext::from_window(handle, &app);
    let submissions = count_searches(&discover, &mut window);
    window.update(|window, cx| {
        let focus = discover.read(cx).focus.clone();
        focus.focus(window, cx);
        window.draw(cx).clear(cx);
    });
    window.simulate_keystrokes("/");
    window.update(|window, cx| {
        let input = discover.read(cx).input.read(cx).focus_handle(cx);
        assert!(input.is_focused(window));
    });
    window.simulate_input("联机");
    assert_eq!(submissions.get(), 0);
    window.simulate_keystrokes("enter");
    assert_eq!(submissions.get(), 1);
    app.read(|cx| {
        let query = &discover.read(cx).request.as_ref().unwrap().query;
        assert!(matches!(query, crate::discover::Query::Search { term, .. } if term == "联机"));
    });
    app.quit();
}
