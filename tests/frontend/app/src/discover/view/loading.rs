// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_core::desktop::content_catalog::Provider;
use axlauncher_core::desktop::events::DesktopLifecycle;
use axlauncher_ui::{Palette, WindowOptions, accessibility_snapshots, kit, px, size};
use gpui::{TestAppContext, VisualTestContext};

use crate::discover::preview::ProjectOrigin;
use crate::discover::tests::{pending_lookup, test_discover};
use crate::i18n::tr;
use axlauncher_ui::PageLayout;

#[cfg(debug_assertions)]
struct SourceSwap {
    selected: Provider,
    loaded: Provider,
}

#[cfg(debug_assertions)]
impl gpui::Render for SourceSwap {
    fn render(
        &mut self,
        _: &mut gpui::Window,
        _: &mut gpui::Context<'_, Self>,
    ) -> impl gpui::IntoElement {
        use axlauncher_ui::{IntoElement, ParentElement, Styled, div, v_flex};
        let tabs = super::super::project_sources::source_tabs(
            [
                (Provider::CurseForge, "CurseForge".into()),
                (Provider::Modrinth, "Modrinth".into()),
            ],
            self.selected,
        );
        v_flex().child(tabs).child(super::source_content(
            self.loaded,
            div().h_12().into_any_element(),
        ))
    }
}

#[cfg(debug_assertions)]
#[test]
fn source_indicator_moves_before_the_new_content_slides_in() -> gpui::Result<()> {
    use gpui::AppContext;
    let app = TestAppContext::single();
    let (handle, view) = axlauncher_ui::test_window!(&app, |cx| {
        Palette::Dark.install(cx);
        cx.set_reduce_motion(false);
        kit::open_window(WindowOptions::default(), cx, |_, cx| {
            cx.new(|_| SourceSwap {
                selected: Provider::Modrinth,
                loaded: Provider::Modrinth,
            })
        })
    })?;
    let mut window = VisualTestContext::from_window(handle, &app);
    let frame = |window: &mut VisualTestContext, ms| {
        app.executor()
            .advance_clock(std::time::Duration::from_millis(ms));
        let indicator = window.update(|w, cx| {
            w.draw(cx).clear(cx);
            let color = axlauncher_ui::SurfaceLevels::current(cx).raised;
            w.painted_quads()
                .into_iter()
                .find(|q| q.background.as_solid() == Some(color))
                .unwrap()
                .bounds
                .left()
        });
        (
            indicator,
            window
                .debug_bounds("project-source-content")
                .unwrap()
                .left(),
        )
    };
    let (start, rest) = frame(&mut window, 0);
    view.update(&mut window, |v, cx| {
        v.selected = Provider::CurseForge;
        cx.notify()
    });
    frame(&mut window, 0);
    let (mid, pending) = frame(&mut window, 40);
    let (end, _) = frame(&mut window, 200);
    assert!(start < mid && mid < end);
    assert_eq!(pending, rest);
    view.update(&mut window, |v, cx| {
        v.loaded = Provider::CurseForge;
        cx.notify()
    });
    frame(&mut window, 0);
    assert!(frame(&mut window, 30).1 > rest);
    assert_eq!(frame(&mut window, 300).1, rest);
    view.update(&mut window, |v, cx| {
        v.loaded = Provider::Modrinth;
        cx.notify()
    });
    frame(&mut window, 0);
    assert!(frame(&mut window, 30).1 < rest);
    app.quit();
    Ok(())
}

#[test]
fn project_loading_follows_the_detail_columns_and_ends_on_error() -> gpui::Result<()> {
    let lifecycle = DesktopLifecycle::start()?;
    let app = TestAppContext::single();
    let __events_110 = lifecycle.events();
    let (handle, discover) = axlauncher_ui::test_window!(&app, |cx| {
        Palette::Dark.install(cx);
        cx.set_reduce_motion(true);
        kit::open_window(WindowOptions::default(), cx, move |window, cx| {
            test_discover(__events_110, window, cx)
        })
    })?;
    let mut window = VisualTestContext::from_window(handle, &app);
    window.update(|_, cx| {
        discover.update(cx, |view, cx| {
            view.enter_full_page(ProjectOrigin::Catalog, cx);
            let query = view.project_query(Provider::Modrinth, "project".into());
            view.request = Some(pending_lookup(query));
        });
    });
    for width in [1200., 720.] {
        window.simulate_resize(size(px(width), px(960.)));
        verify_placeholders(&mut window, width);
        app.read(|cx| {
            assert_eq!(
                discover.read(cx).project_trail(cx),
                Some((None, tr(cx, "navigation.project").to_owned()))
            )
        });
    }
    window.update(|window, cx| {
        let error = axlauncher_scheduler::SchedulerError::Closed;
        let message = error.to_string();
        discover.update(cx, |view, cx| {
            view.finish(Err(error.into()), window, cx);
            cx.notify();
        });
        window.draw(cx).clear(cx);
        let nodes = accessibility_snapshots(window);
        assert!(
            nodes
                .iter()
                .any(|node| node.value() == Some(message.as_str()))
        );
        assert!(!window.painted_quads().iter().any(|quad| {
            quad.bounds
                .size
                .map(|p| px(p.as_f32() / window.scale_factor()))
                == size(px(80.), px(80.))
        }));
    });
    app.quit();
    Ok(())
}

fn verify_placeholders(window: &mut VisualTestContext, width: f32) {
    window.update(|window, cx| {
        window.draw(cx).clear(cx);
        let inset = PageLayout::new(window, cx).inset();
        let nodes = accessibility_snapshots(window);
        let loading = tr(cx, "discover.loading");
        assert!(nodes.iter().all(|node| node.value() != Some(loading)));
        let quads = window
            .painted_quads()
            .into_iter()
            .map(|quad| quad.bounds.map(|p| px(p.as_f32() / window.scale_factor())))
            .collect::<Vec<_>>();
        let element = |w, h| quads.iter().find(|q| q.size == size(px(w), px(h))).unwrap();
        let icon = element(80., 80.);
        let action = element(96., 36.);
        let tabs = element(112., 36.);
        assert!(icon.left() > inset && icon.right() < action.left());
        assert_eq!(icon.center().y, action.center().y);
        assert!(tabs.top() > icon.bottom());
        assert_eq!(tabs.left(), inset);
        let profile = quads
            .iter()
            .find(|q| q.size.width == px(304.) && q.size.height > px(120.));
        if width >= 1040. {
            let profile = profile.expect("compatibility column");
            assert_eq!(profile.top(), tabs.top());
            assert_eq!(profile.right(), px(width) - inset);
        } else {
            assert!(profile.is_none());
            assert!(quads.iter().any(|q| q.size.width == px(width) - inset * 2.
                && q.top() > tabs.bottom()
                && q.size.height > px(150.)));
        }
    });
}
