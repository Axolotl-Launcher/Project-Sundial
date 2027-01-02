// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::panel::RootView;

#[test]
fn new_instance_opens_and_returns_from_home_and_library_at_minimum_size() -> gpui::Result<()> {
    let root = crate::test_tempfile::tempdir()?;
    let data = axlauncher_storage::DataDir::isolated(root.path())?;
    let (snapshot, _lifecycle) = axlauncher_core::host_bootstrap::start(Ok(data))?;
    let app = TestAppContext::single();
    let (handle, view) = axlauncher_ui::test_window!(&app, |cx| {
        Palette::Dark.install(cx);
        cx.set_reduce_motion(true);
        kit::open_window(WindowOptions::default(), cx, |window, cx| {
            cx.new(|cx| RootView::new(crate::Startup::from_snapshot(snapshot), window, cx))
        })
    })?;
    let mut window = VisualTestContext::from_window(handle, &app);
    window.simulate_resize(size(px(720.), px(560.)));
    for (origin, action) in [
        (Page::Home, "home-empty-primary"),
        (Page::Instances, "library-create"),
    ] {
        let entry = element_bounds(&mut window, action);
        click_point(&mut window, entry.center());
        let submit = element_bounds(&mut window, "new-profile-create");
        assert_eq!(
            view.read_with(&window, |root, _| root.selected_page()),
            origin
        );
        let versions = window.debug_bounds("creation-versions").unwrap();
        let config = window.debug_bounds("creation-configuration").unwrap();
        assert_eq!(versions.top(), config.top());
        assert!(versions.right() <= config.left());
        assert!(submit.left() >= config.left() && submit.right() <= px(720.));
        assert!(submit.bottom() <= px(560.) && submit.top() > config.top());
        check_cards(&mut window);
        window.simulate_resize(size(px(1280.), px(840.)));
        check_cards(&mut window);
        window.simulate_resize(size(px(720.), px(560.)));
        let back = element_bounds(&mut window, "navigate-back");
        click_point(&mut window, back.center());
        assert_eq!(view.read_with(&window, |root, _| root.page), origin);
        if origin == Page::Home {
            let library = element_bounds(&mut window, "navigate-instances");
            click_point(&mut window, library.center());
        }
    }
    app.quit();
    Ok(())
}

fn check_cards(window: &mut VisualTestContext) {
    window.update(|win, cx| win.draw(cx).clear(cx));
    let banner = window.debug_bounds("creation-summary").unwrap();
    let cards = [
        "creation-loader-vanilla",
        "creation-loader-fabric",
        "creation-loader-legacy-fabric",
        "creation-loader-quilt",
        "creation-loader-forge",
        "creation-loader-neoforge",
    ]
    .map(|id| window.debug_bounds(id).unwrap());
    let create = window.debug_bounds("new-profile-create").unwrap();
    assert_eq!(banner.left(), cards[0].left());
    assert_eq!(banner.right(), cards[2].right());
    for row in cards.as_chunks::<3>().0 {
        assert!(row[0].size.height >= px(56.));
        assert!(row[0].top() > banner.bottom());
        for pair in row.windows(2) {
            assert_eq!(pair[0].top(), pair[1].top());
            assert!(pair[0].right() < pair[1].left());
        }
    }
    assert!(cards[0].bottom() < cards[3].top());
    let scroll = window.debug_bounds("creation-fields-scroll").unwrap();
    assert!(cards[0].top() >= scroll.top(), "{cards:?} {scroll:?}");
    assert!(scroll.bottom() <= create.top(), "{scroll:?} {create:?}");
}
