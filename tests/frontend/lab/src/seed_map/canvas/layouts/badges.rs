// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::new(point(px(x), px(y)), size(px(w), px(h)))
}

#[test]
fn labels_move_around_other_rooms_without_covering_the_target() {
    let area = rect(120., 284., 536., 322.);
    let mansion = rect(264., 439., 54., 45.);
    let portal = rect(225., 392., 44., 44.);
    let above = place(mansion, px(116.), area, &[mansion]).unwrap();
    assert!(above.intersects(&portal));
    let below = place(mansion, px(116.), area, &[mansion, portal]).unwrap();
    assert!(!below.intersects(&mansion) && !below.intersects(&portal));
    assert!(below.origin.y > mansion.bottom_right().y);
    assert!(place(mansion, px(116.), area, &[area]).is_none());
}

#[test]
fn narrow_windows_fall_back_to_an_icon_or_omit_the_label() {
    let area = rect(70., 302., 170., 134.);
    let target = rect(88., 353., 44., 36.);
    assert!(place(target, px(186.), area, &[target]).is_none());
    let icon = place(target, SIDE, area, &[target]).unwrap();
    assert!(area.contains(&icon.center()));
    assert!(place(target, SIDE, rect(0., 0., 30., 80.), &[]).is_none());
}
