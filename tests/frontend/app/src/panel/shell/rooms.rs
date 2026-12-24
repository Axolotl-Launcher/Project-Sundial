// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use axlauncher_ui::{AppContext, Palette, WindowOptions, kit, px, size};
use gpui::{TestAppContext, VisualTestContext};

#[test]
fn a_room_preview_needs_no_live_account_or_network() -> gpui::Result<()> {
    let root = crate::test_tempfile::tempdir()?;
    let data = axlauncher_storage::DataDir::isolated(root.path())?;
    let (snapshot, _lifecycle) = axlauncher_core::host_bootstrap::start(Ok(data))?;
    let app = TestAppContext::single();
    let (handle, view) = app.update(|cx| {
        Palette::Dark.install(cx);
        cx.set_reduce_motion(true);
        kit::open_window(WindowOptions::default(), cx, |window, cx| {
            cx.new(|cx| RootView::new(crate::Startup::from_snapshot(snapshot), window, cx))
        })
    })?;
    let mut window = VisualTestContext::from_window(handle, &app);
    window.simulate_resize(size(px(720.), px(650.)));
    view.update_in(&mut window, |v, w, cx| v.select_page(Page::Rooms, w, cx));
    window.update(|w, cx| w.draw(cx).clear(cx));
    let bounds = window.debug_bounds("rooms-page").unwrap();
    assert!(bounds.left() > px(0.) && bounds.right() <= px(720.));
    view.update_in(&mut window, |v, w, cx| {
        v.rooms.role = Role::Guest;
        v.rooms
            .code
            .update(cx, |s, cx| s.set_value("bad url", w, cx));
        v.parse_invite(w, cx);
        assert_eq!(v.rooms.problem, Some(Failure::Invite));
        v.rooms
            .code
            .update(cx, |s, cx| s.set_value("a.natfrp.io:25566#sample", w, cx));
        v.parse_invite(w, cx);
        assert!(v.rooms.code.read(cx).value().is_empty());
        assert_eq!(
            v.rooms.invite.as_ref().unwrap().destination(),
            "a.natfrp.io:25566"
        );
        assert_eq!(rooms::snapshot(&v.events).phase, Phase::Idle);
    });
    window.update(|w, cx| w.draw(cx).clear(cx));
    assert!(window.debug_bounds("rooms-page").unwrap().right() <= px(720.));
    app.quit();
    Ok(())
}
