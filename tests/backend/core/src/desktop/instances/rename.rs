// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::desktop::instance_settings::{InstanceTarget, submit_rename};

#[test]
fn instance_commands_deliver_one_scoped_terminal_for_success_and_failure() {
    let lifecycle = crate::desktop::events::DesktopLifecycle::start().unwrap();
    let events = lifecycle.events();
    let temporary = tempfile::tempdir().unwrap();
    let data = DataDir::isolated(temporary.path()).unwrap();
    let instances = DesktopInstances::new(data.clone(), &events);
    let other = DesktopInstances::new(
        DataDir::isolated(temporary.path().join("other")).unwrap(),
        &events,
    );
    let terminal = |event: &EventEnvelope<InstanceRequestSettled>| event.payload().succeeded();
    let (_observe, settled) = observe(&events, instances.scope(), "instance-terminal", terminal);
    let (_other, foreign) = observe(&events, other.scope(), "foreign-terminal", terminal);
    let (_commits, commits) = observe(
        &events,
        instances.scope(),
        "versioned-commit",
        versioned_commit,
    );
    let profiles = data.path(DataPath::Profiles);
    let directory = profile::create(profiles, "Original", Game::new("1.21.11")).unwrap();
    let target = Arc::new(InstanceTarget::new(
        &profile::discover(profiles).instances[0],
        &data,
    ));
    let rename = |name: &str| {
        futures::executor::block_on(submit_rename(
            Arc::clone(&target),
            data.clone().into(),
            events.clone(),
            name.to_owned(),
            None,
        ))
    };
    assert_eq!(rename("New name").unwrap(), directory);
    assert_eq!(settled.try_recv(), Ok(true));
    assert_eq!(commits.try_recv().unwrap().0, 1);

    assert!(rename("").is_err());
    assert_eq!(settled.try_recv(), Ok(false));
    assert!(settled.try_recv().is_err());
    assert!(foreign.try_recv().is_err());
    assert!(commits.try_recv().is_err());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_rename_commit_exposes_only_opaque_folder_identity() {
    use std::num::{NonZeroU8, NonZeroUsize};

    let limit = NonZeroUsize::new(2).unwrap();
    let bus = EventBus::new(BusConfig::new(limit, limit, limit, limit, NonZeroU8::MIN)).unwrap();
    let events = DesktopEvents::with_bus(bus.clone(), &tokio::runtime::Handle::current());
    let root = tempfile::tempdir().unwrap();
    let data = DataDir::isolated(root.path()).unwrap();
    let instances = DesktopInstances::new(data.clone(), &events);
    let profiles = data.path(DataPath::Profiles);
    let source = profiles.join("SecretSourceName");
    let destination = profiles.join("SecretDestinationName");
    std::fs::create_dir_all(&source).unwrap();
    let (_registration, commits) = observe(
        &events,
        instances.scope(),
        "opaque-folders",
        |event: &EventEnvelope<InstanceCommitted>| event.payload().commit(),
    );
    let moved = InstanceFolderMove::new(&source, &destination);
    assert!(moved.moved_from(&source));
    assert!(moved.moved_to(&destination));
    assert!(!moved.moved_from(&destination));
    instances
        .begin_change(CommitSelection::MayChange)
        .unwrap()
        .publish(
            Some(InstanceKey::Profile(Uuid::new_v4()).id()),
            InstanceChange::Renamed {
                display_name_changed: true,
                folder: Some(moved),
            },
        );
    let commit = commits.recv_timeout(DEADLINE).unwrap();
    assert!(matches!(
        commit.change(),
        InstanceChange::Renamed {
            folder: Some(_),
            ..
        }
    ));
    let rendered = format!("{commit:?}");
    for hidden in [
        "SecretSourceName",
        "SecretDestinationName",
        root.path().to_str().unwrap(),
    ] {
        assert!(!rendered.contains(hidden), "commit exposed {hidden}");
    }
    bus.shutdown().await;
}
