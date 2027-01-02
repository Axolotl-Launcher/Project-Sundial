// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn unchanged_choices_do_not_submit_and_a_reversal_stays_visible_until_both_replies() {
    let mut saves = AppearanceSaves::default();
    let saved = SettingsSnapshot::default();
    let field = &mut saves.theme;
    assert!(
        field
            .begin(
                ThemeChoice::Dark,
                SettingsRequest::Theme(ThemeChoice::Dark),
                &saved
            )
            .is_none()
    );
    assert!(matches!(
        field.begin(
            ThemeChoice::Light,
            SettingsRequest::Theme(ThemeChoice::Light),
            &saved
        ),
        Some(SettingsRequest::Theme(ThemeChoice::Light))
    ));
    assert!(
        field
            .begin(
                ThemeChoice::Light,
                SettingsRequest::Theme(ThemeChoice::Light),
                &saved
            )
            .is_none()
    );
    assert!(
        field
            .begin(
                ThemeChoice::Dark,
                SettingsRequest::Theme(ThemeChoice::Dark),
                &saved
            )
            .is_some()
    );
    assert_eq!(field.finish(false, &saved), SaveOutcome::Pending);
    assert!(!field.idle());
    assert_eq!(field.value(Some(&saved)), ThemeChoice::Dark);
    assert_eq!(field.finish(true, &saved), SaveOutcome::Saved);
    assert!(saves.idle());
}

#[test]
fn a_rejected_latest_choice_is_reported_even_if_an_older_reply_arrives_last() {
    let mut saves = AppearanceSaves::default();
    let saved = SettingsSnapshot::default();
    let field = &mut saves.motion;
    assert!(
        field
            .begin(
                MotionPreference::Standard,
                SettingsRequest::MotionPreference(MotionPreference::Standard),
                &saved
            )
            .is_some()
    );
    assert!(
        field
            .begin(
                MotionPreference::Reduced,
                SettingsRequest::MotionPreference(MotionPreference::Reduced),
                &saved
            )
            .is_some()
    );
    assert_eq!(field.finish(true, &saved), SaveOutcome::Pending);
    assert_eq!(field.value(Some(&saved)), MotionPreference::Reduced);
    assert_eq!(field.finish(false, &saved), SaveOutcome::Reverted);
    assert_eq!(field.value(Some(&saved)), MotionPreference::System);
    assert!(saves.idle());
}

#[test]
fn accent_reverts_color_after_a_failed_save() {
    use axlauncher_core::desktop::settings::AccentEdit;
    let mut saves = AppearanceSaves::default();
    let saved = SettingsSnapshot::default();
    let choice = AccentPreferences {
        rgb: [0, 135, 127],
        atmosphere: false,
    };
    let field = &mut saves.accent;
    assert!(
        field
            .begin(
                saved.accent(),
                SettingsRequest::Accent(AccentEdit::Reset),
                &saved
            )
            .is_none()
    );
    assert!(
        matches!(field.begin(choice, SettingsRequest::Accent(AccentEdit::Rgb(choice.rgb)), &saved), Some(SettingsRequest::Accent(AccentEdit::Rgb(next))) if next == choice.rgb)
    );
    assert_eq!(field.value(Some(&saved)), choice);
    assert_eq!(field.finish(true, &saved), SaveOutcome::Reverted);
    assert_eq!(field.value(Some(&saved)), saved.accent());
    assert!(saves.idle());
}
