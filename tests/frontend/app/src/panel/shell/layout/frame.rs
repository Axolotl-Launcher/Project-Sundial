// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::{Page, element_bounds};
use axlauncher_ui::px;
use gpui::{Bounds, Pixels, VisualTestContext};

pub(super) fn assert_page_corner(
    window: &mut VisualTestContext,
    sidebar: Bounds<Pixels>,
    page: Page,
) {
    window.update(|w, _| {
        let scale = w.scale_factor();
        let origin = gpui::point(sidebar.right(), sidebar.top()).scale(scale);
        let layers: Vec<_> = w
            .painted_quads()
            .into_iter()
            .filter(|quad| {
                quad.bounds.origin == origin && quad.content_mask.bounds.origin == origin
            })
            .collect();
        assert!(!layers.is_empty());
        for layer in layers {
            assert_eq!(layer.corner_radii.top_right, px(0.).scale(scale));
            assert_eq!(
                layer.corner_radii.top_left,
                axlauncher_ui::PAGE_RADIUS.scale(scale),
                "{} paints over the page corner at {:?}",
                page.navigation_id(),
                layer.bounds
            );
        }
    });
}

pub(super) fn assert_catalog_layout(
    window: &mut VisualTestContext,
    page: Page,
    left: Pixels,
    right: Pixels,
    heading_bottom: Pixels,
) {
    let body = window.debug_bounds("page-body").unwrap();
    assert_eq!(body.left(), left);
    assert_eq!(body.right(), right);
    let id = if page == Page::Discover {
        "catalog-sort"
    } else {
        "library-sort"
    };
    let sort = element_bounds(window, id);
    assert!(sort.top() > heading_bottom);
    assert!((px(12.)..=px(16.)).contains(&(body.top() - sort.bottom())));
}

pub(super) fn assert_root_trail(window: &mut VisualTestContext, page: Page) {
    assert!(window.debug_bounds("navigate-back").is_none());
    let item = window.debug_bounds("current-page").unwrap();
    let brand = window.debug_bounds("shell-title-bar-brand").unwrap();
    let drag = window.debug_bounds("shell-title-bar-drag").unwrap();
    assert_eq!(item.center().y, brand.center().y + px(1.));
    assert!(item.left() >= brand.right() && item.right() <= drag.left());
    assert!(drag.size.width >= px(54.));
    window.update(|w, cx| {
        let snapshots = axlauncher_ui::accessibility_snapshots(w);
        let id = axlauncher_ui::ElementId::from("current-page");
        let crumb = snapshots
            .iter()
            .find(|n| n.path().last() == Some(&id))
            .unwrap();
        assert_eq!(crumb.label(), Some(page.label(cx)));
    });
}

pub(super) fn assert_settings_layout(window: &mut VisualTestContext, left: Pixels, right: Pixels) {
    assert_settings_platform(window);
    let nav = window.debug_bounds("settings-sidebar").unwrap();
    let heading = window.debug_bounds("settings-heading").unwrap();
    assert_eq!(nav.left() - left, right - heading.right());
    assert_eq!(nav.top(), heading.top());
    assert!(nav.right() < heading.left());
    let total = nav.size.width + heading.size.width;
    assert!((nav.size.width - total * 0.3).abs() <= px(1.));
    let dark = element_bounds(window, "settings.theme.dark");
    let light = element_bounds(window, "settings.theme.light");
    assert_eq!(dark.top(), light.top());
    assert!(dark.right() < light.left() && light.right() < heading.right());
    assert!(light.size.height > px(100.));
}

fn assert_settings_platform(window: &mut VisualTestContext) {
    let version = axlauncher_core::desktop::settings::SettingsClient::os_version();
    window.update(|w, _| {
        let snapshots = axlauncher_ui::accessibility_snapshots(w);
        let footer = |key: &'static str| {
            let id = axlauncher_ui::ElementId::from(key);
            snapshots
                .iter()
                .find(|node| node.path().last() == Some(&id))
                .and_then(|node| node.value())
                .unwrap()
        };
        assert_eq!(
            footer("settings-version"),
            concat!("Axolotl ", env!("CARGO_PKG_VERSION"))
        );
        let platform = footer("settings-platform");
        assert!(!platform.contains('·'));
        assert!(platform.to_lowercase().starts_with(std::env::consts::OS));
        if let Some(version) = version {
            assert!(platform.contains(&version));
        }
    });
}
