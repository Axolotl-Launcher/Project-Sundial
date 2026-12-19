// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

const PAGE: Pixels = px(700.);

fn target(offset: f32, delta: f32, news: f32) -> Wheel {
    wheel_target(px(offset), px(delta), PAGE, px(news), PAGE)
}

#[test]
fn the_first_section_glides_to_its_neighbours() {
    assert_eq!(target(0., 60., 1400.), Wheel::Glide(PAGE));
    assert_eq!(target(120., -60., 1400.), Wheel::Glide(px(0.)));
}

#[test]
fn a_one_page_information_section_glides_both_ways() {
    assert_eq!(target(700., 60., 1400.), Wheel::Glide(px(1400.)));
    assert_eq!(target(700., -60., 1400.), Wheel::Glide(px(0.)));
}

#[test]
fn a_taller_information_section_scrolls_between_its_edges() {
    assert_eq!(target(900., 60., 2000.), Wheel::Free);
    assert_eq!(target(900., -60., 2000.), Wheel::Free);
    assert_eq!(target(1300., 60., 2000.), Wheel::Glide(px(2000.)));
}

#[test]
fn the_news_scrolls_freely_and_returns_from_its_top() {
    assert_eq!(target(1600., 60., 1400.), Wheel::Free);
    assert_eq!(target(1600., -60., 1400.), Wheel::Free);
    assert_eq!(target(1400., -60., 1400.), Wheel::Glide(PAGE));
}

#[test]
fn a_glide_starts_fast_and_lands_exactly() {
    assert_eq!(ease(0.), 0.);
    assert_eq!(ease(1.), 1.);
    assert!(ease(0.5) > 0.5);
}
