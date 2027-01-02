// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn accent_command_publishes_and_reloads_the_same_preference() {
    let fixture = fixture();
    let mut accent = SettingsClient::load(&fixture.data).unwrap().accent();
    accent.rgb = [22, 116, 209];
    let request = SettingsRequest::Accent(AccentEdit::Rgb(accent.rgb));
    let event = reply(fixture.service.submit(request.clone()))
        .unwrap()
        .unwrap();
    assert!(
        matches!(event.payload().change(), SettingsChangeView::Accent(choice) if *choice == accent)
    );
    assert_eq!(event.payload().snapshot().accent(), accent);
    assert_eq!(
        SettingsClient::load(&fixture.data).unwrap().accent(),
        accent
    );
    assert!(reply(fixture.service.submit(request)).unwrap().is_none());
}

#[test]
fn following_the_system_round_trips_without_storing_the_effective_theme() {
    let fixture = fixture();
    let request = SettingsRequest::Theme(ThemeChoice::System);
    let returned = reply(fixture.service.submit(request.clone()))
        .unwrap()
        .unwrap();
    assert_eq!(returned.payload().snapshot().theme(), ThemeChoice::System);
    assert_eq!(
        SettingsClient::load(&fixture.data).unwrap().theme(),
        ThemeChoice::System
    );
    assert!(reply(fixture.service.submit(request)).unwrap().is_none());
}

#[test]
fn a_theme_command_writes_then_publishes_the_committed_snapshot() {
    let fixture = fixture();
    let (sender, observed) = mpsc::channel();
    let data = fixture.data.clone();
    let _reader = fixture
        .lifecycle
        .events()
        .subscribe::<SettingsCommitted>(fixture.service.scope(), "settings-on-disk", move |_| {
            sender.send(SettingsClient::load(&data)).unwrap();
            UiDelivery::Delivered
        })
        .unwrap();
    let returned = reply(
        fixture
            .service
            .submit(SettingsRequest::Theme(ThemeChoice::Light)),
    )
    .unwrap()
    .unwrap();
    let snapshot = returned.payload().snapshot();
    assert_eq!(snapshot.theme(), ThemeChoice::Light);
    assert_eq!(snapshot.origin(), &SettingsOriginView::Stored);

    let event = fixture.committed();
    assert_eq!(event.metadata(), returned.metadata());
    assert_eq!(event.metadata().state_version.unwrap().get(), 1);
    assert_eq!(event.metadata().schema_version.get(), 2);
    assert!(matches!(
        event.payload().change(),
        SettingsChangeView::Theme(ThemeChoice::Light)
    ));
    let settled = fixture.settled();
    assert_eq!(settled.payload().outcome(), SettingsOutcome::Committed);
    let (terminal, state) = (settled.metadata(), event.metadata());
    assert_eq!(terminal.schema_version.get(), 2);
    assert_eq!(terminal.state_version, state.state_version);
    assert_eq!(terminal.causation_id, state.causation_id);
    assert_eq!(terminal.correlation_id, state.correlation_id);
    assert_ne!(terminal.id, state.id);
    fixture.assert_quiet();
    let stored = observed.try_recv().unwrap().unwrap();
    assert_eq!(stored.theme(), ThemeChoice::Light);
    assert_eq!(stored.origin(), &SettingsOriginView::Stored);
}

#[test]
fn setting_the_current_theme_again_publishes_only_a_settled_terminal() {
    let fixture = fixture();
    reply(
        fixture
            .service
            .submit(SettingsRequest::Theme(ThemeChoice::Light)),
    )
    .unwrap();
    fixture.committed();
    fixture.settled();

    let unchanged = reply(
        fixture
            .service
            .submit(SettingsRequest::Theme(ThemeChoice::Light)),
    )
    .unwrap();
    assert!(unchanged.is_none());
    assert_unversioned_terminal(&fixture, SettingsOutcome::Unchanged);
    let changed = reply(
        fixture
            .service
            .submit(SettingsRequest::Theme(ThemeChoice::Dark)),
    )
    .unwrap()
    .unwrap();
    assert_eq!(changed.metadata().state_version.unwrap().get(), 2);
}

#[test]
fn a_rejected_navigation_change_preserves_the_entire_document() {
    let fixture = fixture();
    let path = fixture.data.document(Document::Settings);
    let original = b"[false]";
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, original).unwrap();
    let mut navigation = NavigationPreferences::default();
    navigation.position = NavigationPosition::Left;
    let error = reply(fixture.service.submit(SettingsRequest::Navigation(
        NavigationEdit::Position(navigation.position),
    )))
    .unwrap_err();
    assert!(matches!(
        error,
        SettingsCommandError::Settings(SettingsError::RefusedUnreadable { .. })
    ));
    assert_unversioned_terminal(&fixture, SettingsOutcome::Failed);
    assert_eq!(std::fs::read(path).unwrap(), original);
}

#[test]
fn unchanged_navigation_publishes_only_an_unchanged_terminal() {
    let fixture = fixture();
    reply(
        fixture
            .service
            .submit(SettingsRequest::Theme(ThemeChoice::Light)),
    )
    .unwrap();
    fixture.committed();
    fixture.settled();
    let unchanged = reply(fixture.service.submit(SettingsRequest::Navigation(
        NavigationEdit::Position(NavigationPosition::Top),
    )))
    .unwrap();
    assert!(unchanged.is_none());
    assert_unversioned_terminal(&fixture, SettingsOutcome::Unchanged);
}

#[test]
fn motion_preferences_commit_once_per_change() {
    let fixture = fixture();
    let commit = reply(fixture.service.submit(SettingsRequest::MotionPreference(
        axlauncher_mode::MotionPreference::Standard,
    )))
    .unwrap()
    .unwrap();
    assert_eq!(
        commit.payload().snapshot().motion_preference(),
        axlauncher_mode::MotionPreference::Standard
    );
    fixture.committed();
    fixture.settled();

    let commit = reply(fixture.service.submit(SettingsRequest::MotionPreference(
        axlauncher_mode::MotionPreference::Reduced,
    )))
    .unwrap()
    .unwrap();
    assert_eq!(
        commit.payload().snapshot().motion_preference(),
        axlauncher_mode::MotionPreference::Reduced
    );
    fixture.committed();
    fixture.settled();
    assert_eq!(
        SettingsClient::load(&fixture.data)
            .unwrap()
            .motion_preference(),
        axlauncher_mode::MotionPreference::Reduced
    );
}

#[test]
fn independent_edits_from_the_same_snapshot_publish_the_latest_siblings() {
    let fixture = fixture();
    let initial = SettingsClient::load(&fixture.data).unwrap();
    let mut accent = initial.accent();
    accent.rgb = [45, 60, 200];
    accent.atmosphere = true;
    let mut navigation = initial.navigation();
    navigation.position = NavigationPosition::Left;
    navigation.show_labels = false;
    let mut home = initial.home();
    home.widgets.reverse();
    home.challenge = 2;
    let edits = [
        SettingsRequest::Accent(AccentEdit::Rgb(accent.rgb)),
        SettingsRequest::Navigation(NavigationEdit::ShowLabels(navigation.show_labels)),
        SettingsRequest::Home(HomeEdit::Widgets(home.widgets.clone())),
        SettingsRequest::Accent(AccentEdit::Atmosphere(accent.atmosphere)),
        SettingsRequest::Navigation(NavigationEdit::Position(navigation.position)),
        SettingsRequest::Home(HomeEdit::Challenge(home.challenge)),
    ];
    for edit in edits {
        let event = reply(fixture.service.submit(edit)).unwrap().unwrap();
        let saved = event.payload().snapshot();
        match event.payload().change() {
            SettingsChangeView::Accent(value) => assert_eq!(*value, saved.accent()),
            SettingsChangeView::Navigation(value) => assert_eq!(*value, saved.navigation()),
            other => assert!(matches!(other, SettingsChangeView::Home)),
        }
    }
    let stored = SettingsClient::load(&fixture.data).unwrap();
    assert_eq!(stored.accent(), accent);
    assert_eq!(stored.navigation(), navigation);
    assert_eq!(stored.home(), home);
}
