// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

const PAGE: Pixels = px(700.);

fn target(offset: f32, delta: f32, news: f32) -> Wheel {
    Stops {
        info: PAGE,
        news: px(news),
        end: px(4000.),
    }
    .destination(px(offset), px(delta), None)
}

#[test]
fn the_first_section_glides_to_its_neighbours() {
    assert_eq!(target(0., 60., 1400.), Wheel::Glide(PAGE));
    assert_eq!(target(120., -60., 1400.), Wheel::Glide(px(0.)));
}

#[test]
fn information_only_snaps_back_toward_the_cover() {
    assert_eq!(target(700., 60., 1400.), Wheel::Scroll(px(760.)));
    assert_eq!(target(700., -60., 1400.), Wheel::Glide(px(0.)));
}

#[test]
fn a_taller_information_section_scrolls_between_its_edges() {
    assert_eq!(target(900., 60., 2000.), Wheel::Scroll(px(960.)));
    assert_eq!(target(900., -60., 2000.), Wheel::Scroll(px(840.)));
    assert_eq!(target(1300., 60., 2000.), Wheel::Scroll(px(1360.)));
}

#[test]
fn wheel_steps_cross_the_news_heading_in_both_directions() {
    assert_eq!(target(1600., 60., 1400.), Wheel::Scroll(px(1660.)));
    assert_eq!(target(1600., -60., 1400.), Wheel::Scroll(px(1540.)));
    assert_eq!(target(1400., -60., 1400.), Wheel::Scroll(px(1340.)));
    assert_eq!(target(1380., 60., 1400.), Wheel::Scroll(px(1440.)));
    assert_eq!(target(1420., -60., 1400.), Wheel::Scroll(px(1360.)));
}

#[test]
fn a_glide_starts_fast_and_lands_exactly() {
    assert_eq!(ease(0.), 0.);
    assert_eq!(ease(1.), 1.);
    assert!(ease(0.5) > 0.5);
}

#[test]
fn a_feed_glide_accumulates_forward_and_reverses_from_the_visible_offset() {
    let stops = Stops {
        info: PAGE,
        news: PAGE * 2.,
        end: px(4000.),
    };
    let glide = Glide {
        start: px(1550.),
        target: px(1750.),
        began: Instant::now(),
        duration: SCROLL,
        snap: false,
    };
    let visible = glide.at(glide.began + SCROLL / 2);
    assert!(visible > glide.start && visible < glide.target);
    assert_eq!(
        stops.destination(visible, px(50.), Some(glide)),
        Wheel::Scroll(px(1800.))
    );
    assert_eq!(
        stops.destination(visible, px(-50.), Some(glide)),
        Wheel::Scroll(visible - px(50.))
    );
    assert_eq!(
        stops.destination(visible, px(-600.), Some(glide)),
        Wheel::Scroll(visible - px(600.))
    );
    assert_eq!(
        stops.destination(px(3999.), px(80.), None),
        Wheel::Scroll(stops.end)
    );
}

#[test]
fn reverse_input_does_not_wait_for_the_old_snap_to_finish() {
    let stops = Stops {
        info: PAGE,
        news: PAGE * 2.,
        end: px(4000.),
    };
    let glide = Glide {
        start: px(0.),
        target: PAGE,
        began: Instant::now(),
        duration: SNAP,
        snap: true,
    };
    let visible = glide.at(glide.began + SNAP / 3);
    assert_eq!(
        stops.destination(visible, px(60.), Some(glide)),
        Wheel::Glide(PAGE)
    );
    assert_eq!(
        stops.destination(visible, px(-60.), Some(glide)),
        Wheel::Glide(px(0.))
    );
}

#[test]
fn the_pinned_header_starts_hidden_even_when_the_cover_has_no_scroll_range() {
    let scroll = Scroll::default();
    for page in [Pixels::ZERO, sticky::HEIGHT, PAGE] {
        let geometry = Geometry {
            page,
            inset: Pixels::ZERO,
            name: px(24.),
        };
        assert_eq!(scroll.progress(geometry), 0.);
    }
}
