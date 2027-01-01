// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::settings::{wait_for_save, with_settings_data};
use super::{Page, click_point, element_bounds, find_element_bounds, hover_point, tile_checked};
use crate::panel::RootView;
use axlauncher_core::desktop::settings::{LauncherLanguage, NavigationPosition};
use axlauncher_ui::{
    ActiveTheme, Entity, NavigationLayout, PageLayout, Palette, TITLE_BAR_HEIGHT,
    accessibility_snapshots, point, px, size,
};
use gpui::{
    Bounds, MouseButton, MouseDownEvent, MouseUpEvent, Pixels, TestAppContext, VisualTestContext,
};
use std::time::Duration;

fn with_shell(
    run: impl FnOnce(&TestAppContext, &mut VisualTestContext, &Entity<RootView>),
) -> gpui::Result<()> {
    with_settings_data(|app, window, view, _| run(app, window, view))
}

fn draw(window: &mut VisualTestContext) {
    window.update(|w, cx| w.draw(cx).clear(cx));
}

fn click(window: &mut VisualTestContext, id: &'static str) {
    let target = element_bounds(window, id);
    click_point(window, target.center());
    draw(window);
}

fn position(window: &mut VisualTestContext, top: bool) {
    click(
        window,
        if top {
            "settings.navigation.top"
        } else {
            "settings.navigation.left"
        },
    );
}

fn bounds(window: &mut VisualTestContext, id: &'static str) -> Bounds<Pixels> {
    window
        .debug_bounds(id)
        .unwrap_or_else(|| panic!("missing {id}"))
}

const MENU_ITEMS: usize = super::PRIMARY.len() + super::FOOTER.len();

#[path = "adaptive/account.rs"]
mod account;

#[path = "adaptive/backdrop.rs"]
mod backdrop;

fn captions(window: &mut VisualTestContext) -> Vec<Page> {
    [
        (Page::Home, "navigate-home-caption"),
        (Page::Discover, "navigate-discover-caption"),
        (Page::Instances, "navigate-instances-caption"),
        (Page::Screenshots, "navigate-screenshots-caption"),
        (Page::Rooms, "navigate-rooms-caption"),
        (Page::Lab, "navigate-lab-caption"),
        (Page::Settings, "navigate-settings-caption"),
        #[cfg(feature = "dev-tools")]
        (Page::Debug, "navigate-debug-caption"),
        #[cfg(feature = "dev-tools")]
        (Page::ComponentPreview, "navigate-component-preview-caption"),
    ]
    .into_iter()
    .filter_map(|(p, id)| window.debug_bounds(id).map(|_| p))
    .collect()
}

fn assert_underline(window: &mut VisualTestContext, page: Page) {
    let button = element_bounds(window, page.navigation_id());
    let line = bounds(window, "top-navigation-underline");
    assert!(
        (line.center().x - button.center().x).abs() <= px(1.),
        "{line:?} / {button:?}"
    );
    assert_eq!(line.bottom(), button.bottom());
    assert_eq!(line.size.height, px(3.));
    assert!(line.size.width < button.size.width);
    window.update(|w, _| assert_eq!(tile_checked(w, page), Some(true)));
}

#[test]
fn sidebar_and_title_icons_show_immediate_tooltips_on_the_correct_side() -> gpui::Result<()> {
    with_shell(|_, window, _| {
        position(window, false);
        check_account_spacing(window, 16.);
        assert!(find_element_bounds(window, "navigation-separate").is_none());
        click(window, "navigation-labels");
        let rail = element_bounds(window, "main-sidebar");
        assert_eq!(rail.size.width, px(56.));
        let home = element_bounds(window, "navigate-home");
        assert_eq!(home.size, size(px(44.), px(44.)));
        hover_point(window, home.center());
        let tip = element_bounds(window, "quiet-tooltip-bubble");
        assert!(tip.left() >= home.right());
        hover_point(window, point(px(400.), px(390.)));
        assert!(find_element_bounds(window, "quiet-tooltip-bubble").is_none());
        position(window, true);
        assert!(captions(window).is_empty());
        let home = element_bounds(window, "navigate-home");
        hover_point(window, home.center());
        let tip = element_bounds(window, "quiet-tooltip-bubble");
        assert!(tip.top() >= home.bottom());
        assert!(captions(window).is_empty());
        assert_underline(window, Page::Settings);
        click_point(window, home.center());
        assert!(find_element_bounds(window, "quiet-tooltip-bubble").is_none());
        assert_underline(window, Page::Home);
    })
}

fn check_account_spacing(window: &mut VisualTestContext, gap: f32) {
    if let Some(minimize) = window.debug_bounds("shell-minimize") {
        let account = bounds(window, "title-account-slot");
        assert_eq!(minimize.left() - account.right(), px(gap));
    }
}

#[test]
fn top_menu_keeps_its_center_and_current_page_when_the_caption_follows_hover() -> gpui::Result<()> {
    with_shell(|app, window, view| {
        app.read(|cx| {
            let preferences = view.read(cx).navigation_preferences;
            assert_eq!(preferences.position, NavigationPosition::Top);
            assert!(preferences.show_labels);
        });
        for language in [
            LauncherLanguage::English,
            LauncherLanguage::SimplifiedChinese,
        ] {
            app.update(|cx| crate::i18n::set_language(language, cx));
            check_language(window, language);
        }
        for_each_decoration(window, check_title_decoration);
        app.read(|cx| assert_eq!(view.read(cx).page, Page::Settings));
    })
}

fn for_each_decoration(
    window: &mut VisualTestContext,
    check: impl Fn(&mut VisualTestContext, gpui::Decorations),
) {
    let handle = window.update(|w, _| w.window_handle());
    let client = gpui::Decorations::Client {
        tiling: gpui::Tiling::default(),
    };
    let tiled = gpui::Decorations::Client {
        tiling: gpui::Tiling {
            left: true,
            bottom: true,
            ..Default::default()
        },
    };
    window.simulate_resize(size(px(800.), px(640.)));
    for decorations in [client, tiled, gpui::Decorations::Server] {
        window.simulate_window_decorations_change(handle, decorations);
        draw(window);
        check(window, decorations);
    }
}

fn check_title_decoration(window: &mut VisualTestContext, decorations: gpui::Decorations) {
    check_title_fit(window, 800.);
    if cfg!(target_os = "linux") {
        assert_eq!(
            window.debug_bounds("shell-close").is_some(),
            decorations != gpui::Decorations::Server
        );
    }
}

fn check_language(window: &mut VisualTestContext, language: LauncherLanguage) {
    let initial = window.update(|_, cx| crate::main_window_options(cx).window_bounds.unwrap());
    let viewport = initial.get_bounds().size;
    assert_eq!(viewport, size(px(1260.), px(840.)));
    window.simulate_resize(viewport);
    draw(window);
    check_title_fit(window, viewport.width.into());
    assert_eq!(
        captions(window).len(),
        MENU_ITEMS,
        "{language:?} at startup"
    );
    for width in [640., 720., 820., 1128., 1600.] {
        check_language_width(window, language, width);
    }
}

fn check_language_width(window: &mut VisualTestContext, language: LauncherLanguage, width: f32) {
    window.simulate_resize(size(px(width), px(640.)));
    draw(window);
    check_title_fit(window, width);
    let before = bounds(window, "top-navigation");
    let visible = captions(window);
    if width == 640.
        && (language == LauncherLanguage::English || window.debug_bounds("shell-close").is_some())
    {
        assert_eq!(visible, vec![Page::Settings], "{language:?} at {width}");
    }
    if visible.len() == 1 {
        for page in [Page::Home, Page::Screenshots, Page::Instances, Page::Lab] {
            let pointer = element_bounds(window, page.navigation_id()).center();
            hover_point(window, pointer);
            draw(window);
            assert_eq!(captions(window), vec![page]);
            assert_eq!(bounds(window, "top-navigation"), before);
            assert!(element_bounds(window, page.navigation_id()).contains(&pointer));
            assert_underline(window, Page::Settings);
        }
        hover_point(window, point(px(280.), px(80.)));
        draw(window);
        assert_eq!(captions(window), vec![Page::Settings]);
    } else {
        assert_eq!(visible.len(), MENU_ITEMS, "{language:?} at {width}");
    }
    if width == 1600. {
        assert_eq!(visible.len(), MENU_ITEMS);
    }
}

fn check_title_fit(window: &mut VisualTestContext, width: f32) {
    let menu = bounds(window, "top-navigation");
    let download = bounds(window, "download-center-trigger");
    let drag = bounds(window, "shell-title-bar-drag");
    let title = bounds(window, "shell-title-bar");
    let centered = title.center().x;
    let half_menu = menu.size.width / 2.;
    let after_drag = drag.left() + px(54.) + half_menu;
    let before_download = download.left() - px(8.) - half_menu;
    let expected = centered.min(before_download).max(after_drag);
    assert!(
        (menu.center().x - expected).abs() <= px(1.),
        "{menu:?} / {download:?} at {width}"
    );
    assert_eq!(menu.top(), title.top());
    assert_eq!(menu.size.height, TITLE_BAR_HEIGHT);
    assert!(drag.size.width >= px(54.));
    assert!(
        drag.right() <= menu.left(),
        "{drag:?} / {menu:?} at {width}"
    );
    assert!(download.left() >= menu.right(), "{menu:?} / {download:?}");
    let tools = bounds(window, "shell-tools");
    assert!(tools.left() >= menu.right() || tools.right() <= menu.left());
    if let Some(caption) = window.debug_bounds("shell-minimize") {
        assert!(menu.right() <= caption.left());
    }
    assert!(window.debug_bounds("current-page").is_none());
    assert!(find_element_bounds(window, "main-sidebar").is_none());
    assert_underline(window, Page::Settings);
}

#[path = "adaptive/preferences.rs"]
mod preferences;

#[test]
fn navigation_keeps_the_material_visible_while_hovered_pressed_and_selected() -> gpui::Result<()> {
    with_shell(|app, window, _| {
        window.simulate_resize(size(px(1600.), px(760.)));
        for palette in [Palette::Dark, Palette::Light] {
            app.update(|cx| palette.apply(cx));
            for top in [true, false] {
                position(window, top);
                if top {
                    let caption = bounds(window, "navigate-settings-caption");
                    let settings = bounds(window, "navigate-settings");
                    assert_eq!(caption.center().y, settings.center().y + px(2.));
                }
                for _ in 0..2 {
                    for page in [Page::Settings, Page::Home] {
                        check_press(window, page, top);
                    }
                    click(window, "navigation-labels");
                }
            }
        }
    })
}

fn check_press(window: &mut VisualTestContext, page: Page, top: bool) {
    let target = element_bounds(window, page.navigation_id());
    let position = target.center();
    hover_point(window, position);
    assert_navigation_material(window, target, top, false);
    window.simulate_event(MouseDownEvent {
        position,
        button: MouseButton::Left,
        click_count: 1,
        ..Default::default()
    });
    assert_navigation_material(window, target, top, page == Page::Settings);
    window.simulate_event(MouseUpEvent {
        position: point(px(400.), px(390.)),
        button: MouseButton::Left,
        click_count: 1,
        ..Default::default()
    });
    assert_navigation_material(window, target, top, false);
}

fn assert_navigation_material(
    window: &mut VisualTestContext,
    target: Bounds<Pixels>,
    top: bool,
    selected_pressed: bool,
) {
    window.update(|w, cx| {
        w.draw(cx).clear(cx);
        let area = target.scale(w.scale_factor());
        let covered = w.painted_quads().into_iter().any(|quad| {
            quad.bounds.contains(&area.center())
                && quad.bounds.size.width <= area.size.width
                && quad.bounds.size.height <= area.size.height
                && quad.background.as_solid().is_some_and(|color| color.a > 0.)
        });
        assert!(!covered, "navigation painted a background at {target:?}");
    });
    if top {
        assert_underline(window, Page::Settings);
    } else {
        let active = bounds(window, "navigate-settings");
        let mark = bounds(window, "sidebar-selection");
        assert_eq!(mark.size.width, px(3.));
        assert_eq!(mark.center().y, active.center().y);
        assert_eq!(mark.left(), active.left());
        window.update(|w, cx| {
            let color = w
                .painted_quads()
                .into_iter()
                .filter(|q| q.bounds == mark.scale(w.scale_factor()))
                .filter_map(|q| q.background.as_solid())
                .find(|color| color.a > 0.)
                .expect("visible sidebar selection");
            let alpha = if selected_pressed { 0.72 } else { 1. };
            assert_eq!(color, cx.theme().ring.opacity(alpha));
        });
    }
}

#[test]
fn top_navigation_keeps_detail_back_and_the_origin_at_minimum_size() -> gpui::Result<()> {
    with_shell(|app, window, view| {
        position(window, true);
        check_account_spacing(window, 8.);
        window.simulate_resize(size(px(720.), px(560.)));
        click(window, "navigate-home");
        click(window, "home-empty-primary");
        let submit = element_bounds(window, "new-profile-create");
        assert!(
            submit.bottom() <= px(560.) && submit.right() <= px(720.),
            "{submit:?}"
        );
        assert_underline(window, Page::Home);
        check_detail_title(window);
        window.simulate_resize(size(px(720.), px(560.)));
        draw(window);
        click(window, "navigate-back");
        app.read(|cx| assert_eq!(view.read(cx).page, Page::Home));
        assert!(window.debug_bounds("navigate-back").is_none());
        assert!(window.debug_bounds("page-breadcrumbs").is_none());
    })
}

fn check_detail_title(window: &mut VisualTestContext) {
    let logo = bounds(window, "title-brand-logo");
    assert!(window.debug_bounds("title-brand-name").is_none());
    check_detail_controls(window);
    for width in [1600., 1800.] {
        window.simulate_resize(size(px(width), px(840.)));
        draw(window);
        check_detail_controls(window);
        assert_eq!(bounds(window, "title-brand-logo"), logo);
    }
    assert!(window.debug_bounds("title-brand-name").is_some());
}

fn check_detail_controls(window: &mut VisualTestContext) {
    let logo = bounds(window, "title-brand-logo");
    let back = bounds(window, "navigate-back");
    let path = bounds(window, "page-breadcrumbs");
    let row = bounds(window, "top-navigation");
    if let Some(name) = window.debug_bounds("title-brand-name") {
        assert!(logo.right() <= name.left() && name.right() <= back.left());
    }
    assert!(logo.right() <= back.left() && back.right() <= path.left());
    assert!(back.bottom() <= TITLE_BAR_HEIGHT && path.size.width > px(0.));
    assert!(path.right() <= row.left());
    window.update(|w, cx| {
        let nodes = accessibility_snapshots(w);
        let current = nodes
            .iter()
            .find(|node| node.path().last() == Some(&gpui::ElementId::from("current-page")))
            .unwrap();
        assert_eq!(current.label(), Some(crate::i18n::tr(cx, "library.new")));
        assert!(!nodes.iter().any(|node| {
            node.path()
                .contains(&gpui::ElementId::from("creation-back"))
        }));
    });
}

#[path = "adaptive/motion.rs"]
mod motion;

#[path = "adaptive/rail.rs"]
mod rail;
