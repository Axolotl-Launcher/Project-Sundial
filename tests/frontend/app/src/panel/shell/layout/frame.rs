// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::{Page, element_bounds};
use axlauncher_ui::px;
use gpui::{Pixels, VisualTestContext};

pub(super) fn assert_page_corners(w: &gpui::Window, left: Pixels, page: Page) {
    let scale = w.scale_factor();
    let left = left.scale(scale);
    let top = axlauncher_ui::TITLE_BAR_HEIGHT.scale(scale);
    let right = (w.viewport_size().width - px(6.)).scale(scale);
    let bottom = (w.viewport_size().height - px(6.)).scale(scale);
    let mut edges = [0; 4];
    for layer in w
        .painted_quads()
        .into_iter()
        .filter(|quad| quad.content_mask.bounds.contains(&quad.bounds.origin))
    {
        let rect = layer.bounds;
        let radii = layer.corner_radii;
        let at_left = (rect.left() - left).0.abs() <= 1.;
        let at_right = rect.right() == right;
        let corners = [
            (at_left && rect.top() == top, radii.top_left),
            (at_right && rect.top() == top, radii.top_right),
            (at_left && rect.bottom() == bottom, radii.bottom_left),
            (at_right && rect.bottom() == bottom, radii.bottom_right),
        ];
        for (index, (_, radius)) in corners.into_iter().enumerate().filter(|(_, (hit, _))| *hit) {
            edges[index] += 1;
            assert_eq!(
                radius,
                px(16.).scale(scale),
                "{page:?} corner {index}, {rect:?}"
            );
        }
    }
    assert!(
        edges.iter().all(|count| *count >= 2),
        "{page:?} at {left:?}, {edges:?}"
    );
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
    let system = element_bounds(window, "settings.theme.system");
    assert!(light.right() < system.left() && system.right() < heading.right());
    assert!(light.size.height < px(96.));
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
