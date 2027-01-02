// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::super::layout::background_alpha;
use super::*;

fn rail_width(window: &mut VisualTestContext) -> Pixels {
    find_element_bounds(window, "main-sidebar").map_or(Pixels::ZERO, |rail| rail.size.width)
}

#[test]
fn the_last_and_first_sidebar_pixels_animate_in_both_directions() -> gpui::Result<()> {
    with_shell(|app, window, _| {
        position(window, false);
        check_round_trip(app, window, px(72.));
        app.update(crate::enable_reduced_motion);
        click(window, "navigation-labels");
        check_round_trip(app, window, px(56.));
    })
}

fn check_round_trip(app: &TestAppContext, window: &mut VisualTestContext, width: Pixels) {
    app.update(crate::enable_standard_balanced_motion);
    let closing = sample_rail(app, window, true);
    let opening = sample_rail(app, window, false);
    assert_eq!(closing.first(), Some(&width));
    assert_eq!(closing.last(), Some(&Pixels::ZERO));
    assert_eq!(opening.first(), Some(&Pixels::ZERO));
    assert_eq!(opening.last(), Some(&width));
    assert!(closing.windows(2).all(|w| w[1] <= w[0]), "{closing:?}");
    assert!(opening.windows(2).all(|w| w[1] >= w[0]), "{opening:?}");
    for samples in [closing, opening] {
        assert!(
            samples.iter().any(|&w| w > Pixels::ZERO && w < px(4.)),
            "{samples:?}"
        );
    }
}

fn sample_rail(app: &TestAppContext, window: &mut VisualTestContext, top: bool) -> Vec<Pixels> {
    let account_right = bounds(window, "title-account-slot").right();
    position(window, top);
    let mut samples = vec![rail_width(window)];
    for _ in 0..32 {
        app.executor().advance_clock(Duration::from_millis(8));
        samples.push(rail_width(window));
        assert_eq!(bounds(window, "title-account-slot").right(), account_right);
    }
    samples
}

#[test]
fn settings_columns_track_the_visible_rail_during_a_reversal() -> gpui::Result<()> {
    with_shell(|app, window, _| {
        position(window, false);
        app.update(crate::enable_standard_balanced_motion);
        position(window, true);
        motion::advance(app, window, 88);
        let middle = rail_width(window);
        assert!(middle > Pixels::ZERO && middle < px(72.));
        check_columns(window);
        position(window, false);
        assert_eq!(rail_width(window), middle);
        motion::advance(app, window, 44);
        check_columns(window);
        motion::advance(app, window, 300);
        assert_eq!(rail_width(window), px(72.));
        check_columns(window);
    })
}

fn check_columns(window: &mut VisualTestContext) {
    let width = rail_width(window);
    let left = width + px(6.) * (1. - f32::from(width) / 72.);
    super::super::layout::assert_page_frame(window, left, Page::Settings);
    let nav = bounds(window, "settings-sidebar");
    let heading = bounds(window, "settings-heading");
    let combined = nav.size.width + heading.size.width;
    let inset = window.update(|w, cx| PageLayout::new(w, cx).inset());
    assert!((nav.left() - left - inset).abs() <= px(1.));
    assert!(
        (nav.size.width - combined * 0.3).abs() <= px(1.),
        "{width:?} {nav:?} {heading:?}"
    );
}

#[test]
fn the_departing_title_menu_fades_without_duplicate_navigation_targets() -> gpui::Result<()> {
    with_shell(|app, window, _| {
        window.simulate_resize(size(px(760.), px(660.)));
        draw(window);
        let home = element_bounds(window, "navigate-home");
        let line = bounds(window, "top-navigation-underline");
        let full = background_alpha(window, line);
        app.update(crate::enable_standard_balanced_motion);
        position(window, false);
        motion::advance(app, window, 84);
        assert_eq!(bounds(window, "top-navigation-underline"), line);
        let partial = background_alpha(window, line);
        assert!(partial > 0. && partial < full, "{partial} / {full}");
        assert_single_destination(window, false);
        let menu = bounds(window, "top-navigation");
        assert!(menu.right() <= bounds(window, "download-center-trigger").left());
        click_point(window, home.center());
        assert!(window.debug_bounds("settings-sidebar").is_some());
        position(window, true);
        assert_single_destination(window, true);
        assert_eq!(background_alpha(window, line), partial);
        motion::advance(app, window, 300);
        assert_eq!(background_alpha(window, line), full);
        position(window, false);
        motion::advance(app, window, 300);
        assert!(window.debug_bounds("top-navigation").is_none());
        assert_single_destination(window, false);
    })
}

fn assert_single_destination(window: &mut VisualTestContext, top: bool) {
    let id = gpui::ElementId::from("navigate-home");
    window.update(|w, _| {
        let targets: Vec<_> = accessibility_snapshots(w)
            .into_iter()
            .filter(|item| item.path().last() == Some(&id))
            .collect();
        assert_eq!(targets.len(), 1);
        assert_eq!(targets[0].bounds().bottom() <= TITLE_BAR_HEIGHT, top);
    });
}

#[cfg(feature = "dev-tools")]
#[test]
fn downloads_expand_only_after_the_title_menu_has_left() -> gpui::Result<()> {
    use axlauncher_core::desktop::{downloads::debug, settings::SettingsSnapshot};

    with_settings_data(|app, window, view, data| {
        let center = app.read(|cx| view.read(cx).events.download_center());
        let (id, transfer) = debug::probe(
            &center,
            &data.clone().into(),
            &SettingsSnapshot::download_options(None),
            "A long download title",
            "http://127.0.0.1:1/file".into(),
        )
        .unwrap();
        let downloads = app.read(|cx| view.read(cx).downloads.clone());
        downloads.update(window, |downloads, cx| {
            downloads.set_visible(true, cx);
            downloads.set_visible(false, cx);
        });
        window.simulate_resize(size(px(800.), px(660.)));
        draw(window);
        let compact = bounds(window, "download-center-trigger");
        app.update(crate::enable_standard_balanced_motion);
        position(window, false);
        motion::advance(app, window, 72);
        let leaving = bounds(window, "top-navigation");
        let trigger = bounds(window, "download-center-trigger");
        assert_eq!(trigger.size.width, compact.size.width);
        assert!(trigger.left() >= leaving.right());
        motion::advance(app, window, 300);
        assert!(bounds(window, "download-center-trigger").size.width > compact.size.width);
        assert!(center.cancel(id));
        assert!(matches!(transfer(), Err(debug::ProbeError::Cancelled)));
    })
}

#[test]
fn sidebar_selection_stretches_across_the_footer_then_retracts() -> gpui::Result<()> {
    with_shell(|app, window, _| {
        window.simulate_resize(size(px(1128.), px(820.)));
        draw(window);
        position(window, false);
        app.update(crate::enable_standard_balanced_motion);
        let line = "sidebar-selection";
        let start = bounds(window, line);
        let end = bounds(window, "navigate-instances").center().y;
        click(window, "navigate-instances");
        assert_eq!(bounds(window, line), start);
        motion::advance(app, window, 120);
        let extending = bounds(window, line);
        assert!(extending.top() < start.top());
        assert_eq!(extending.bottom(), start.bottom());
        motion::advance(app, window, 80);
        let full = bounds(window, line);
        assert_eq!(full.top(), end - start.size.height / 2.);
        assert_eq!(full.bottom(), start.bottom());
        assert_visible_selection(window, full);
        motion::advance(app, window, 100);
        let shrinking = bounds(window, line);
        assert_eq!(shrinking.top(), full.top());
        assert!(shrinking.bottom() < full.bottom());
        motion::advance(app, window, 300);
        let settled = bounds(window, line);
        assert_eq!(settled.size, start.size);
        assert_eq!(settled.center().y, end);
        click(window, "navigate-settings");
        motion::advance(app, window, 120);
        let returning = bounds(window, line);
        assert_eq!(returning.top(), settled.top());
        assert!(returning.bottom() > settled.bottom());
        assert!((returning.size.height - extending.size.height).abs() <= px(1.));
        app.update(crate::enable_reduced_motion);
        draw(window);
        assert_eq!(bounds(window, line), start);
    })
}

fn assert_visible_selection(window: &mut VisualTestContext, line: Bounds<Pixels>) {
    let (scale, quads, ring) =
        window.update(|w, cx| (w.scale_factor(), w.painted_quads(), cx.theme().ring));
    let area = line.scale(scale);
    let inset = line.size.width;
    for y in [line.top() + inset, line.center().y, line.bottom() - inset] {
        let sample = point(line.center().x, y).scale(scale);
        assert!(
            quads.iter().any(|quad| {
                quad.bounds == area
                    && quad.background.as_solid() == Some(ring)
                    && quad.content_mask.bounds.contains(&sample)
            }),
            "selection clipped at {y:?}"
        );
    }
}

#[test]
fn compact_sidebar_redirects_a_stretched_selection_without_jumping() -> gpui::Result<()> {
    with_shell(|app, window, view| {
        position(window, false);
        click(window, "navigation-labels");
        window.simulate_resize(size(px(640.), px(660.)));
        draw(window);
        app.update(crate::enable_standard_balanced_motion);
        let line = "sidebar-selection";
        let start = bounds(window, line);
        click(window, "navigate-home");
        motion::advance(app, window, 200);
        let stretched = bounds(window, line);
        assert_eq!(stretched.bottom(), start.bottom());
        assert_eq!(
            stretched.top(),
            bounds(window, "navigate-home").center().y - start.size.height / 2.
        );
        let target = bounds(window, "navigate-instances");
        click_point(window, point(stretched.center().x, target.center().y));
        draw(window);
        assert_eq!(bounds(window, line), stretched);
        motion::advance(app, window, 100);
        let redirected = bounds(window, line);
        assert!(redirected.top() > stretched.top());
        assert!(redirected.bottom() < stretched.bottom());
        motion::advance(app, window, 500);
        let end = bounds(window, line);
        assert_eq!(end.size, start.size);
        assert_eq!(
            end.center().y,
            bounds(window, "navigate-instances").center().y
        );
        app.read(|cx| assert_eq!(view.read(cx).page, Page::Instances));
    })
}
