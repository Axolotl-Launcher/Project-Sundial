// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_core::desktop::settings::LauncherLanguage;
use gpui::TestAppContext;

use super::*;
use crate::i18n::set_language;

#[test]
fn installed_packs_explain_world_setup_only_for_root_data_packs() {
    let instance = InstanceId::from_profile("a36b338e-730e-41a7-9362-ecf7e5268de5").unwrap();
    let cx = TestAppContext::single();
    for language in [
        LauncherLanguage::English,
        LauncherLanguage::SimplifiedChinese,
    ] {
        cx.update(|cx| {
            set_language(language, cx);
            let installed = |root_data_packs| {
                let outcome = ModpackTerminalOutcome::Installed {
                    instance,
                    root_data_packs,
                };
                let (tone, message) = attempt_notice(&outcome, "Fixture", "", cx).unwrap();
                assert!(matches!(tone, NotificationType::Success));
                message
            };
            let plain = installed(false);
            let notice = tr(cx, "modpacks.datapacks");
            assert!(plain.contains("Fixture"));
            assert!(!plain.contains(notice));
            assert_eq!(installed(true), format!("{plain}\n{notice}"));
        });
    }
    cx.quit();
}
