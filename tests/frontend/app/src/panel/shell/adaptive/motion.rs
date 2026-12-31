// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

pub(super) fn advance(app: &TestAppContext, window: &mut VisualTestContext, ms: u64) {
    app.executor().advance_clock(Duration::from_millis(ms));
    draw(window);
}

#[test]
fn menu_layout_motion_reverses_and_can_settle_immediately() -> gpui::Result<()> {
    with_shell(|app, window, _| {
        position(window, false);
        app.update(crate::enable_standard_balanced_motion);
        click(window, "navigation-labels");
        advance(app, window, 35);
        let halfway = element_bounds(window, "main-sidebar").size.width;
        assert!(halfway > px(56.) && halfway < px(72.), "{halfway:?}");
        click(window, "navigation-labels");
        advance(app, window, 250);
        assert_eq!(element_bounds(window, "main-sidebar").size.width, px(72.));
        position(window, true);
        advance(app, window, 48);
        let leaving = element_bounds(window, "main-sidebar").size.width;
        assert!(leaving > px(0.) && leaving < px(72.), "{leaving:?}");
        assert!(bounds(window, "navigate-settings").bottom() <= TITLE_BAR_HEIGHT);
        advance(app, window, 300);
        click(window, "navigation-separate");
        advance(app, window, 64);
        let moved = bounds(window, "top-navigation").top();
        assert!(moved > px(0.) && moved < TITLE_BAR_HEIGHT);
        click(window, "navigation-separate");
        advance(app, window, 300);
        assert_eq!(bounds(window, "top-navigation").top(), px(0.));
        app.update(crate::enable_reduced_motion);
        click(window, "navigation-separate");
        assert_eq!(bounds(window, "top-navigation").top(), TITLE_BAR_HEIGHT);
        app.read(|cx| assert_eq!(NavigationLayout::current(cx), NavigationLayout::SeparateRow));
        let expanded = bounds(window, "top-navigation").bottom();
        app.update(crate::enable_standard_balanced_motion);
        position(window, false);
        advance(app, window, 48);
        let collapsing = element_bounds(window, "main-sidebar").top();
        assert!(
            collapsing > TITLE_BAR_HEIGHT && collapsing < expanded,
            "{collapsing:?}"
        );
        advance(app, window, 300);
        assert_eq!(
            element_bounds(window, "main-sidebar").top(),
            TITLE_BAR_HEIGHT
        );
    })
}

#[test]
fn rapid_hover_and_leave_keep_the_current_page_underlined() -> gpui::Result<()> {
    with_shell(|app, window, _| {
        position(window, true);
        window.simulate_resize(size(px(720.), px(640.)));
        draw(window);
        let start = bounds(window, "top-navigation");
        app.update(crate::enable_standard_balanced_motion);
        for page in [Page::Home, Page::Instances, Page::Lab, Page::Screenshots] {
            let pointer = element_bounds(window, page.navigation_id()).center();
            hover_point(window, pointer);
            draw(window);
            advance(app, window, 38);
            let menu = bounds(window, "top-navigation");
            assert!(
                (menu.size.width - start.size.width).abs() <= px(1.),
                "{menu:?} / {start:?}"
            );
            assert!(bounds(window, page.navigation_id()).contains(&pointer));
            assert_underline(window, Page::Settings);
        }
        advance(app, window, 240);
        assert_eq!(captions(window), vec![Page::Screenshots]);
        hover_point(window, point(px(300.), px(180.)));
        draw(window);
        advance(app, window, 240);
        assert_eq!(captions(window), vec![Page::Settings]);
        assert_underline(window, Page::Settings);
    })
}

#[test]
fn top_underline_stretches_from_the_old_item_then_retracts_to_the_new_one() -> gpui::Result<()> {
    with_shell(|app, window, _| {
        position(window, true);
        window.simulate_resize(size(px(1600.), px(760.)));
        draw(window);
        app.update(crate::enable_standard_balanced_motion);
        let line = "top-navigation-underline";
        let start = bounds(window, line);
        click(window, "navigate-instances");
        advance(app, window, 120);
        let extending = bounds(window, line);
        assert!(extending.left() < start.left());
        assert!((extending.right() - start.right()).abs() <= px(1.));
        advance(app, window, 80);
        let full = bounds(window, line);
        assert!(full.left() < extending.left());
        assert!((full.right() - start.right()).abs() <= px(1.));
        advance(app, window, 100);
        let shrinking = bounds(window, line);
        assert!((shrinking.left() - full.left()).abs() <= px(1.));
        assert!(shrinking.right() < full.right());
        advance(app, window, 300);
        assert_underline(window, Page::Instances);
        let end = bounds(window, line);
        assert!((end.left() - full.left()).abs() <= px(1.));
        click(window, "navigate-settings");
        advance(app, window, 120);
        let returning = bounds(window, line);
        assert!((returning.left() - end.left()).abs() <= px(1.));
        assert!(returning.right() > end.right());
        app.update(crate::enable_reduced_motion);
        draw(window);
        assert_underline(window, Page::Settings);
    })
}

#[test]
fn the_underline_changes_course_in_flight_and_follows_the_last_click() -> gpui::Result<()> {
    with_shell(|app, window, view| {
        position(window, true);
        click(window, "navigation-separate");
        window.simulate_resize(size(px(1600.), px(760.)));
        draw(window);
        app.update(crate::enable_standard_balanced_motion);
        let start = bounds(window, "top-navigation-underline").center().x;
        click(window, "navigate-home");
        advance(app, window, 38);
        let moving = bounds(window, "top-navigation-underline").center().x;
        let home = bounds(window, "navigate-home").center().x;
        assert!(
            moving > home && moving < start,
            "{home:?} / {moving:?} / {start:?}"
        );
        advance(app, window, 162);
        let stretched = bounds(window, "top-navigation-underline");
        click(window, "navigate-instances");
        assert_eq!(bounds(window, "top-navigation-underline"), stretched);
        advance(app, window, 100);
        let redirected = bounds(window, "top-navigation-underline");
        assert!(redirected.left() > stretched.left());
        assert!(redirected.right() < stretched.right());
        advance(app, window, 500);
        assert_underline(window, Page::Instances);
        app.read(|cx| assert_eq!(view.read(cx).page, Page::Instances));
    })
}

#[test]
fn reversing_labels_or_row_does_not_cover_title_tools() -> gpui::Result<()> {
    with_shell(|app, window, _| {
        position(window, true);
        window.simulate_resize(size(px(800.), px(640.)));
        draw(window);
        app.update(crate::enable_standard_balanced_motion);
        for control in ["navigation-labels", "navigation-separate"] {
            click(window, control);
            advance(app, window, 42);
            assert_clear(window);
            click(window, control);
            advance(app, window, 30);
            assert_clear(window);
            advance(app, window, 300);
            check_title_fit(window, 800.);
        }
    })
}

fn assert_clear(window: &mut VisualTestContext) {
    let menu = bounds(window, "top-navigation");
    let tools = bounds(window, "shell-tools");
    assert!(menu.right() <= tools.left(), "{menu:?} / {tools:?}");
    assert!(menu.center().x <= px(401.));
}

fn resize(window: &mut VisualTestContext, width: f32) {
    window.simulate_resize(size(px(width), px(720.)));
    draw(window);
}

#[test]
fn guest_action_stays_labeled_and_yields_space_smoothly_on_home() -> gpui::Result<()> {
    with_shell(|app, window, _| {
        resize(window, 640.);
        let full = bounds(window, "title-account-slot");
        let download = bounds(window, "download-center-trigger");
        assert!(full.size.width > px(70.) && full.left() >= download.right());
        assert_eq!(captions(window), vec![Page::Settings]);
        app.update(crate::enable_standard_balanced_motion);
        click(window, "navigate-home");
        advance(app, window, 300);
        advance(app, window, 40);
        let leaving = bounds(window, "title-account-slot");
        assert!(leaving.size.width > px(0.) && leaving.size.width < full.size.width);
        assert_eq!(leaving.right(), full.right());
        let moving = bounds(window, "download-center-trigger");
        assert!(moving.left() > download.left());
        assert!(bounds(window, "top-navigation").right() <= moving.left());
        advance(app, window, 300);
        assert!(window.debug_bounds("title-account-slot").is_none());
        click(window, "navigate-settings");
        advance(app, window, 300);
        advance(app, window, 40);
        let entering = bounds(window, "title-account-slot");
        assert!(entering.size.width > px(0.) && entering.size.width < full.size.width);
        advance(app, window, 300);
        assert_eq!(bounds(window, "title-account-slot"), full);
    })
}

#[test]
fn brand_caption_reverses_without_moving_the_logo_or_blocking_drag() -> gpui::Result<()> {
    with_shell(|app, window, _| {
        resize(window, 1800.);
        let mark = bounds(window, "title-brand-logo");
        let full = bounds(window, "title-brand-name").size.width;
        app.update(crate::enable_standard_balanced_motion);
        resize(window, 720.);
        advance(app, window, 40);
        let partial = bounds(window, "title-brand-name").size.width;
        assert!(partial > px(0.) && partial < full, "{partial:?} / {full:?}");
        assert_eq!(bounds(window, "title-brand-logo"), mark);
        let drag = bounds(window, "shell-title-bar-drag");
        let menu = bounds(window, "top-navigation");
        assert!(drag.right() <= menu.left() && drag.size.width >= px(54.));
        resize(window, 1800.);
        advance(app, window, 24);
        let returning = bounds(window, "title-brand-name").size.width;
        assert!(
            returning > partial && returning < full,
            "{partial:?} -> {returning:?} / {full:?}"
        );
        advance(app, window, 300);
        assert_eq!(bounds(window, "title-brand-name").size.width, full);
        app.update(crate::enable_reduced_motion);
        resize(window, 640.);
        assert!(window.debug_bounds("title-brand-name").is_none());
        click(window, "navigation-separate");
        assert_eq!(bounds(window, "title-brand-name").size.width, full);
    })
}

fn assert_title_avatar(window: &mut VisualTestContext) {
    let capsule = bounds(window, "account-capsule");
    window.update(|w, _| {
        let scale = w.scale_factor();
        let avatar = w
            .painted_quads()
            .into_iter()
            .find(|quad| {
                capsule.scale(scale).contains(&quad.bounds.center())
                    && quad.bounds.size == size(px(24.), px(24.)).scale(scale)
                    && quad.content_mask.bounds.contains(&quad.bounds.origin)
            })
            .expect("title account portrait");
        let radii = avatar.corner_radii;
        assert_eq!(
            [
                radii.top_left,
                radii.top_right,
                radii.bottom_left,
                radii.bottom_right
            ],
            [px(11.).scale(scale); 4]
        );
    });
}

#[test]
fn title_account_keeps_its_anchor_and_collapses_before_menu_labels() -> gpui::Result<()> {
    with_shell(|app, window, view| {
        let accounts = app.read(|cx| view.read(cx).accounts.clone());
        accounts.update(window, |panel, cx| {
            panel.set_test_player("LongPlayerName16");
            cx.notify();
        });
        resize(window, 1800.);
        let full = bounds(window, "account-capsule").size.width;
        assert_title_avatar(window);
        assert!(full > px(100.));
        assert!(window.debug_bounds("title-account-name").is_some());
        app.update(crate::enable_standard_balanced_motion);
        resize(window, 720.);
        advance(app, window, 48);
        let partial = bounds(window, "account-capsule");
        assert!(
            partial.size.width > px(34.) && partial.size.width < full,
            "{partial:?}"
        );
        assert!(
            bounds(window, "top-navigation").right()
                <= bounds(window, "download-center-trigger").left()
        );
        advance(app, window, 300);
        let compact = bounds(window, "account-capsule");
        assert_title_avatar(window);
        assert_eq!(compact.size.width, px(34.));
        assert_eq!(partial.right(), compact.right());
        assert!(window.debug_bounds("title-account-name").is_none());
        resize(window, 1800.);
        advance(app, window, 50);
        let opening = bounds(window, "account-capsule");
        assert!(opening.size.width > px(34.) && opening.size.width < full);
        advance(app, window, 300);
        assert_eq!(bounds(window, "account-capsule").size.width, full);
        app.update(crate::enable_reduced_motion);
        let mut menu_first = false;
        for width in (640..=1800).step_by(40) {
            resize(window, width as f32);
            let name = window.debug_bounds("title-account-name").is_some();
            let all = captions(window).len() == MENU_ITEMS;
            assert!(!name || all, "account expanded before tabs at {width}");
            menu_first |= !name && all;
            check_title_fit(window, width as f32);
        }
        assert!(menu_first);
    })
}

#[test]
fn both_top_menus_round_the_page_and_full_width_backgrounds() -> gpui::Result<()> {
    with_shell(|_, window, view| {
        position(window, true);
        check_page_corners(window, view, NavigationLayout::TitleBar);
        click(window, "navigation-separate");
        check_page_corners(window, view, NavigationLayout::SeparateRow);
    })
}

fn check_page_corners(
    window: &mut VisualTestContext,
    view: &Entity<RootView>,
    layout: NavigationLayout,
) {
    for page in [Page::Home, Page::Discover, Page::Settings] {
        view.update(window, |root, cx| {
            root.page = page;
            cx.notify();
        });
        draw(window);
        assert_top_corners(window, page, layout);
    }
}

fn assert_top_corners(window: &mut VisualTestContext, page: Page, layout: NavigationLayout) {
    window.update(|w, cx| {
        assert_eq!(NavigationLayout::current(cx), layout);
        let scale = w.scale_factor();
        let top = (TITLE_BAR_HEIGHT + layout.row_height(w)).scale(scale);
        let width = w.viewport_size().width.scale(scale);
        let layers = w.painted_quads().into_iter().filter(|quad| {
            quad.bounds.top() == top
                && quad.bounds.size.width == width
                && quad.content_mask.bounds.contains(&quad.bounds.origin)
        });
        let mut count = 0;
        for quad in layers {
            count += 1;
            let corners = quad.corner_radii;
            assert_eq!(corners.top_left, px(22.).scale(scale), "{page:?}");
            assert_eq!(corners.top_right, corners.top_left, "{page:?}");
        }
        assert!(count >= 2, "{page:?}");
    });
}
