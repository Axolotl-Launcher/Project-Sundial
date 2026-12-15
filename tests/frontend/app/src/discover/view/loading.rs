// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_core::desktop::content_catalog::Provider;
use axlauncher_core::desktop::events::DesktopLifecycle;
use axlauncher_ui::{Palette, WindowOptions, accessibility_snapshots, kit, px, size};
use gpui::{TestAppContext, VisualTestContext};

use super::PAGE_INSET;
use crate::discover::preview::ProjectOrigin;
use crate::discover::tests::{pending_lookup, test_discover};
use crate::i18n::tr;

#[test]
fn project_loading_follows_the_detail_columns_and_ends_on_error() -> gpui::Result<()> {
    let lifecycle = DesktopLifecycle::start()?;
    let app = TestAppContext::single();
    let (handle, discover) = app.update(|cx| {
        Palette::Dark.install(cx);
        cx.set_reduce_motion(true);
        kit::open_window(WindowOptions::default(), cx, |window, cx| {
            test_discover(lifecycle.events(), window, cx)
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
        assert!(icon.left() > PAGE_INSET && icon.right() < action.left());
        assert_eq!(icon.center().y, action.center().y);
        assert!(tabs.top() > icon.bottom());
        assert_eq!(tabs.left(), PAGE_INSET);
        let profile = quads
            .iter()
            .find(|q| q.size.width == px(304.) && q.size.height > px(120.));
        if width >= 1040. {
            let profile = profile.expect("compatibility column");
            assert_eq!(profile.top(), tabs.top());
            assert_eq!(profile.right(), px(width) - PAGE_INSET);
        } else {
            assert!(profile.is_none());
            assert!(
                quads
                    .iter()
                    .any(|q| q.size.width == px(width) - PAGE_INSET * 2.
                        && q.top() > tabs.bottom()
                        && q.size.height > px(150.))
            );
        }
    });
}
