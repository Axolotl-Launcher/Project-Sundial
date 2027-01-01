// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

fn select_player(app: &TestAppContext, window: &mut VisualTestContext, view: &Entity<RootView>) {
    let accounts = app.read(|cx| view.read(cx).accounts.clone());
    accounts.update(window, |panel, cx| {
        panel.set_test_player("LongPlayerName16");
        cx.notify();
    });
    draw(window);
}

#[test]
fn home_keeps_a_clickable_title_avatar_in_each_navigation_layout() -> gpui::Result<()> {
    with_shell(|app, window, view| {
        select_player(app, window, view);
        position(window, false);
        check_reader_avatar(window, view);
        position(window, true);
        check_reader_avatar(window, view);
        click(window, "navigation-separate");
        check_reader_avatar(window, view);
    })
}

fn check_reader_avatar(window: &mut VisualTestContext, view: &Entity<RootView>) {
    click(window, "navigate-home");
    let avatar = bounds(window, "account-capsule");
    assert_eq!(avatar.size, size(px(34.), px(34.)));
    assert!(window.debug_bounds("title-account-name").is_none());
    view.update(window, |root, cx| {
        root.page = Page::Article;
        cx.notify();
    });
    draw(window);
    assert_eq!(bounds(window, "account-capsule"), avatar);
    open_account_center(window, avatar);
    window.update(|_, cx| assert_eq!(view.read(cx).page, Page::Accounts));
    click(window, "navigate-settings");
}

fn open_account_center(window: &mut VisualTestContext, avatar: Bounds<Pixels>) {
    click_point(window, avatar.center());
    draw(window);
    let center = bounds(window, "menu-account-center");
    click_point(window, center.center());
    draw(window);
}

#[test]
fn home_avatar_stays_anchored_while_the_name_retracts_and_returns() -> gpui::Result<()> {
    with_shell(|app, window, view| {
        window.simulate_resize(size(px(1800.), px(760.)));
        select_player(app, window, view);
        let full = bounds(window, "account-capsule");
        assert!(full.size.width > px(100.));
        app.update(crate::enable_standard_balanced_motion);
        click(window, "navigate-home");
        motion::advance(app, window, 300);
        motion::advance(app, window, 40);
        let moving = bounds(window, "account-capsule");
        assert_eq!(moving.right(), full.right());
        assert!(moving.size.width > px(34.) && moving.size.width < full.size.width);
        motion::advance(app, window, 300);
        let avatar = bounds(window, "account-capsule");
        assert_eq!(avatar.right(), full.right());
        assert_eq!(avatar.size.width, px(34.));
        assert!(window.debug_bounds("title-account-name").is_none());
        app.update(crate::enable_reduced_motion);
        open_account_center(window, avatar);
        app.read(|cx| assert_eq!(view.read(cx).page, Page::Accounts));
        assert_eq!(bounds(window, "account-capsule"), full);
    })
}
