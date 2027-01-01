// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn icon_reveal_moves_from_name_tint_to_plain_cover() {
    let app = crate::kit::TestAppContext::single();
    app.update(|cx| {
        for palette in [Palette::Light, Palette::Dark] {
            palette.install(cx);
            let tint = name_color("Alpha").mix_oklab(cx.theme().background, 0.8);
            let plain = cover_fill(cx);
            assert_ne!(tint, plain);
            assert_eq!(fallback_fill("Alpha", 0., cx), tint);
            assert_eq!(fallback_fill("Alpha", 1., cx), plain);
            let early = fallback_fill("Alpha", 0.25, cx);
            let late = fallback_fill("Alpha", 0.75, cx);
            assert!((early.l - tint.l).abs() < (late.l - tint.l).abs());
            assert!((late.l - plain.l).abs() < (early.l - plain.l).abs());
        }
    });
}
