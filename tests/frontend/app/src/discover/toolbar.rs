// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use axlauncher_core::desktop::settings::LauncherLanguage;
use gpui::TestAppContext;

#[test]
fn result_labels_use_the_actual_range_even_for_short_pages() {
    let app = TestAppContext::single();
    for (language, kind, single_page) in [
        (LauncherLanguage::SimplifiedChinese, "模组", "共 12 个模组"),
        (LauncherLanguage::English, "Mod", "Mod · 12 results"),
    ] {
        app.update(|cx| {
            crate::i18n::set_language(language, cx);
            assert_eq!(count_label(kind, 12, None, cx), single_page);
            assert_eq!(
                count_label(kind, 368, Some(0..16), cx),
                format!("{kind} · 1–16 / 368")
            );
            assert_eq!(
                count_label(kind, 31, Some(13..29), cx),
                format!("{kind} · 14–29 / 31")
            );
            assert_eq!(
                count_label(kind, 30, Some(29..30), cx),
                format!("{kind} · 30 / 30")
            );
        });
    }
    app.quit();
}
