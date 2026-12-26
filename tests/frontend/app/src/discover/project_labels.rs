use super::compact_count;
use gpui::TestAppContext;

#[test]
fn project_counts_use_the_launcher_language() {
    use axlauncher_core::desktop::settings::LauncherLanguage;
    let app = TestAppContext::single();
    app.update(|cx| {
        crate::i18n::set_language(LauncherLanguage::SimplifiedChinese, cx);
        assert_eq!(compact_count(5180, cx), "5180");
        assert_eq!(compact_count(47_000, cx), "4.7万");
        crate::i18n::set_language(LauncherLanguage::TraditionalChinese, cx);
        assert_eq!(compact_count(100_000_000, cx), "1億");
        crate::i18n::set_language(LauncherLanguage::English, cx);
        assert_eq!(compact_count(47_000, cx), "47K");
    });
    app.quit();
}
