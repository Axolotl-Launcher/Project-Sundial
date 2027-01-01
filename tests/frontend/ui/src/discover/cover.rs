// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn pending_backdrop_keeps_the_project_tint_in_both_themes() {
    let app = crate::kit::TestAppContext::single();
    app.update(|cx| {
        for palette in [Palette::Light, Palette::Dark] {
            palette.install(cx);
            let tint = name_color("Alpha").mix_oklab(cx.theme().background, 0.8);
            let plain = cover_fill(cx);
            assert_ne!(tint, plain);
            assert_eq!(fallback_fill("Alpha", cx), tint);
            assert_ne!(fallback_fill("Beta", cx), tint);
        }
    });
}
