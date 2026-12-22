// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use axlauncher_core::desktop::settings::LauncherLanguage;

#[test]
fn warnings_are_prominent_and_check_dates_are_relative_to_now() {
    for status in [
        Status::Malware,
        Status::OtherPlatform,
        Status::Unconfirmed,
        Status::Warning,
    ] {
        assert!(elevated(status));
    }
    assert!(!elevated(Status::NotChecked));
    assert!(!elevated(Status::Passed));
    let app = gpui::TestAppContext::single();
    app.update(|cx| {
        crate::i18n::set_language(LauncherLanguage::SimplifiedChinese, cx);
        assert_eq!(
            checked_at("2026-01-01T00:00:00Z", 1768176000, cx).as_deref(),
            Some("上次检查于 11 天前")
        );
        assert!(checked_at("invalid", 100, cx).is_none());
    });
    app.quit();
}
