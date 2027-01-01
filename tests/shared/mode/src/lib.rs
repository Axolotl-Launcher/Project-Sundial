// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use super::*;

#[test]
fn performance_and_balanced_capabilities_keep_both_branches() {
    let performance = ModeSource::new(Mode::Performance).api().capabilities();
    let balanced = ModeSource::new(Mode::Balanced).api().capabilities();

    assert!(performance.motion_forced_reduced());
    assert!(!performance.allows_full_motion());
    assert!(!performance.allows_long_timers());
    assert!(!performance.allows_expensive_effects());
    assert!(performance.simplified_ui());
    assert!(!performance.prefetch_enabled());
    assert_eq!(
        performance.polling_interval(Duration::from_secs(5), Duration::from_secs(20)),
        Duration::from_secs(20)
    );
    assert_eq!(performance.cache_capacity(64, 16), 16);
    assert_eq!(performance.prefetch_budget(8, 1), 1);
    assert_eq!(performance.decode_samples(4, 1), 1);
    assert_eq!(performance.background_workers(4, 1), 1);
    assert_eq!(performance.choose("full", "simple"), "simple");

    assert!(!balanced.motion_forced_reduced());
    assert!(balanced.allows_full_motion());
    assert!(balanced.allows_long_timers());
    assert!(balanced.allows_expensive_effects());
    assert!(!balanced.simplified_ui());
    assert!(balanced.prefetch_enabled());
    assert_eq!(
        balanced.polling_interval(Duration::from_secs(5), Duration::from_secs(20)),
        Duration::from_secs(5)
    );
    assert_eq!(balanced.cache_capacity(64, 16), 64);
    assert_eq!(balanced.prefetch_budget(8, 1), 8);
    assert_eq!(balanced.decode_samples(4, 1), 4);
    assert_eq!(balanced.background_workers(4, 1), 4);
    assert_eq!(balanced.choose("full", "simple"), "full");
}

#[test]
fn balanced_mode_follows_explicit_preference_and_system_fallback() {
    let balanced = ModeSource::new(Mode::Balanced).api();

    assert_eq!(
        balanced.motion_behavior(MotionPreference::System, true),
        MotionBehavior::Reduced
    );
    assert_eq!(
        balanced.motion_behavior(MotionPreference::System, false),
        MotionBehavior::Standard
    );
    assert_eq!(
        balanced.motion_behavior(MotionPreference::Reduced, false),
        MotionBehavior::Reduced
    );
    assert_eq!(
        balanced.motion_behavior(MotionPreference::Standard, true),
        MotionBehavior::Standard
    );
    assert_eq!(
        balanced.motion_behavior(MotionPreference::Standard, false),
        MotionBehavior::Standard
    );
}

#[test]
fn performance_mode_forces_reduced_motion_for_every_preference() {
    let performance = ModeSource::new(Mode::Performance).api();

    for preference in [
        MotionPreference::System,
        MotionPreference::Reduced,
        MotionPreference::Standard,
    ] {
        for system_reduced in [false, true] {
            assert_eq!(
                performance.motion_behavior(preference, system_reduced),
                MotionBehavior::Reduced
            );
        }
    }
}

#[test]
fn mode_switch_notifies_subscribers_and_restores_previous_capabilities() {
    let source = ModeSource::new(Mode::Performance);
    let api = source.api();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let notifications = Arc::new(AtomicUsize::new(0));
    let subscription = {
        let seen = Arc::clone(&seen);
        let notifications = Arc::clone(&notifications);
        api.subscribe(move |capabilities| {
            notifications.fetch_add(1, Ordering::SeqCst);
            seen.lock().unwrap().push(capabilities);
        })
    };

    assert!(api.capabilities().motion_forced_reduced());
    assert!(source.set_mode(Mode::Balanced));
    assert!(!api.capabilities().motion_forced_reduced());
    assert!(api.capabilities().allows_long_timers());
    assert_eq!(notifications.load(Ordering::SeqCst), 1);
    assert!(!source.set_mode(Mode::Balanced));
    assert_eq!(notifications.load(Ordering::SeqCst), 1);

    let snapshot = seen.lock().unwrap().clone();
    assert!(!snapshot[0].motion_forced_reduced());
    assert!(snapshot[0].allows_expensive_effects());

    assert!(source.set_mode(Mode::Performance));
    assert!(api.capabilities().motion_forced_reduced());
    assert!(!api.capabilities().prefetch_enabled());
    assert_eq!(notifications.load(Ordering::SeqCst), 2);
    drop(subscription);

    assert!(source.set_mode(Mode::Balanced));
    assert_eq!(notifications.load(Ordering::SeqCst), 2);
}

#[test]
fn cloned_sources_share_one_runtime_state() {
    let source = ModeSource::new(Mode::Performance);
    let clone = source.clone();
    let api = source.api();
    let other_api = clone.api();

    assert!(api.capabilities().simplified_ui());
    clone.set_mode(Mode::Balanced);
    assert!(!api.capabilities().simplified_ui());
    assert!(!other_api.capabilities().simplified_ui());
    assert!(!source.set_mode(Mode::Balanced));
}

#[test]
fn repeated_subscribe_and_drop_does_not_leak_or_duplicate_callbacks() {
    let source = ModeSource::new(Mode::Performance);
    let api = source.api();
    let notifications = Arc::new(AtomicUsize::new(0));
    for _ in 0..8 {
        let notifications = Arc::clone(&notifications);
        let subscription = api.subscribe(move |_| {
            notifications.fetch_add(1, Ordering::SeqCst);
        });
        drop(subscription);
    }
    let kept = {
        let notifications = Arc::clone(&notifications);
        api.subscribe(move |_| {
            notifications.fetch_add(1, Ordering::SeqCst);
        })
    };
    assert!(source.set_mode(Mode::Balanced));
    assert_eq!(notifications.load(Ordering::SeqCst), 1);
    drop(kept);
    assert!(source.set_mode(Mode::Performance));
    assert_eq!(notifications.load(Ordering::SeqCst), 1);
}

#[test]
fn default_source_uses_balanced_mode_with_system_motion() {
    let source = ModeSource::default();
    assert_eq!(Mode::default(), Mode::Balanced);
    assert!(!source.api().capabilities().motion_forced_reduced());
    assert!(source.api().capabilities().allows_full_motion());
    assert_eq!(MotionPreference::default(), MotionPreference::System);
    assert!(MotionPreference::default().follows_system());
}
