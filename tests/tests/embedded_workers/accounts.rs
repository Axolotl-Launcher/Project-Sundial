// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::sync::mpsc;

use super::*;
use axlauncher_core::desktop::accounts::Change;
use axlauncher_core::desktop::accounts::{
    AccountCommit, AccountCommitted, CommittedChange, SelectionChange, for_root,
};
use axlauncher_core::desktop::events::{DesktopEvents, DesktopLifecycle, RootScope};
use axlauncher_event::{
    CallbackError, CallbackOptions, DispatchOutcome, EventEnvelope, PostHook, Registration,
    ScopedRegistration,
};

struct AccountEvents(mpsc::Sender<AccountCommit>);

impl PostHook<AccountCommitted> for AccountEvents {
    async fn after(
        &self,
        event: &EventEnvelope<AccountCommitted>,
        _: DispatchOutcome,
    ) -> Result<(), CallbackError> {
        self.0.send(event.payload().commit()).unwrap();
        Ok(())
    }
}

#[test]
fn account_events_follow_the_user_across_workspaces() {
    let dir = tempfile::tempdir().unwrap();
    let lifecycle = DesktopLifecycle::start().unwrap();
    let events = lifecycle.events();
    let connect = |workspace: &str, user: &str| {
        for_root(
            DataDir::isolated(dir.path().join(workspace))
                .unwrap()
                .with_account_home(dir.path().join(user))
                .unwrap(),
            &events,
        )
    };
    let service = connect("game", "one");
    let shared = connect("other", "one");
    let other = connect("game", "two");
    assert_eq!(service.root(), shared.root());
    let (_observer, received) = observe(&events, service.root());
    let (_other_observer, other_events) = observe(&events, other.root());
    let (initial, _) = run(service.change(Change::Read)).unwrap();
    assert!(initial.selected().is_none());
    let (snapshot, notice) = run(service.change(Change::AddOffline {
        name: "FixturePlayer".into(),
        uuid: String::new(),
    }))
    .unwrap();
    assert!(notice.is_none());
    let key = snapshot.selected_key().unwrap();
    assert_change(
        &received,
        CommittedChange::OfflineAdded(key),
        SelectionChange(Some(key)),
    );
    assert_eq!(
        run(shared.change(Change::Read)).unwrap().0.selected_key(),
        Some(key)
    );
    assert!(
        run(other.change(Change::Read))
            .unwrap()
            .0
            .selected()
            .is_none()
    );
    run(service.change(Change::Select(Some(key)))).unwrap();
    assert!(
        run(other.change(Change::Select(Some(key))))
            .unwrap()
            .1
            .is_some()
    );
    run(shared.change(Change::Remove(key))).unwrap();
    assert_change(
        &received,
        CommittedChange::Removed(key),
        SelectionChange(None),
    );
    assert!(received.try_recv().is_err());
    assert!(other_events.try_recv().is_err());
}

fn observe(
    events: &DesktopEvents,
    scope: RootScope,
) -> (ScopedRegistration, mpsc::Receiver<AccountCommit>) {
    let (sent, received) = mpsc::channel();
    let options = CallbackOptions::new("account-smoke", 0, DEADLINE);
    let observer = events
        .register(
            scope.event_scope(),
            Registration::post_hook(options, AccountEvents(sent)),
        )
        .unwrap();
    (observer, received)
}

fn assert_change(
    events: &mpsc::Receiver<AccountCommit>,
    change: CommittedChange,
    selection: SelectionChange,
) {
    let commit = events.recv_timeout(DEADLINE).unwrap();
    let rendered = format!("{commit:?}");
    for hidden in ["token", "password", "secret", "://"] {
        assert!(!rendered.contains(hidden), "commit exposed {hidden}");
    }
    assert_eq!(commit, AccountCommit::new(change, Some(selection)));
}

fn isolated_service(
    dir: &tempfile::TempDir,
    events: &DesktopEvents,
) -> std::sync::Arc<axlauncher_core::desktop::accounts::DesktopAccounts> {
    for_root(
        DataDir::isolated(dir.path())
            .unwrap()
            .with_isolated_accounts(),
        events,
    )
}

#[test]
fn in_process_accounts_need_no_worker_cache_or_executable() {
    let dir = tempfile::tempdir().unwrap();
    let lifecycle = DesktopLifecycle::start().unwrap();
    let service = isolated_service(&dir, &lifecycle.events());
    run(service.change(Change::Read)).unwrap();
    assert!(!service.data_dir().path(DataPath::Cache).exists());
    assert!(!dir.path().join("device-users").exists());
}

#[test]
fn a_closed_desktop_rejects_account_reads_and_mutations() {
    let dir = tempfile::tempdir().unwrap();
    let lifecycle = DesktopLifecycle::start().unwrap();
    let service = isolated_service(&dir, &lifecycle.events());
    run(service.change(Change::Read)).unwrap();
    drop(lifecycle);
    assert!(run(service.change(Change::Read)).is_err());
    assert!(run(service.change(Change::Select(None))).is_err());
}

#[test]
fn independent_desktops_serialize_writes_to_one_user_document() {
    let dir = tempfile::tempdir().unwrap();
    let a = DesktopLifecycle::start().unwrap();
    let b = DesktopLifecycle::start().unwrap();
    let first = isolated_service(&dir, &a.events());
    let second = isolated_service(&dir, &b.events());
    let create = |name: &str| Change::AddOffline {
        name: name.to_owned(),
        uuid: String::new(),
    };
    std::thread::scope(|scope| {
        let writer = scope.spawn(|| run(first.change(create("First"))).unwrap());
        assert!(run(second.change(create("Second"))).unwrap().1.is_none());
        assert!(writer.join().unwrap().1.is_none());
    });
    let (snapshot, _) = run(first.change(Change::Read)).unwrap();
    assert_eq!(snapshot.iter().len(), 2);
    assert_eq!(snapshot.revision(), 2);
}

#[test]
fn a_failed_import_preserves_the_live_snapshot_and_sends_no_commit() {
    let dir = tempfile::tempdir().unwrap();
    let lifecycle = DesktopLifecycle::start().unwrap();
    let events = lifecycle.events();
    let service = isolated_service(&dir, &events);
    let (_watch, received) = observe(&events, service.root());
    let old = run(service.change(Change::Read)).unwrap().0;
    let (next, error) =
        run(service.change(Change::Import(dir.path().join("missing.json")))).unwrap();
    assert!(error.is_some());
    assert!(old == next);
    assert!(received.try_recv().is_err());
}
