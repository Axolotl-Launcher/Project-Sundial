use std::{sync::mpsc, time::Duration};

use axlauncher_core::desktop::accounts::{
    AccountId, AccountSessionApplied, LauncherAccount, root_scope,
};
use axlauncher_core::desktop::events::{DesktopLifecycle, RootScope};
use axlauncher_event::{
    CallbackError, CallbackOptions, DispatchOutcome, EventEnvelope, EventScope, PostHook,
    Registration,
};
use axlauncher_storage::DataDir;

use super::*;

#[cfg(debug_assertions)]
#[test]
fn pending_sign_in_methods_keep_the_row_size_and_close_button() -> gpui::Result<()> {
    use axlauncher_ui::{
        ElementId, Palette, WindowOptions, accessibility_snapshots, kit, px, size,
    };
    use gpui::{TestAppContext, VisualTestContext};

    let lifecycle = DesktopLifecycle::start()?;
    let app = TestAppContext::single();
    let (handle, panel) = app.update(|cx| {
        Palette::Dark.install(cx);
        cx.set_reduce_motion(true);
        kit::open_window(WindowOptions::default(), cx, |window, cx| {
            cx.new(|cx| AccountsPanel::new(None, None, lifecycle.events(), window, cx))
        })
    })?;
    let mut test = VisualTestContext::from_window(handle, &app);
    test.simulate_resize(size(px(720.), px(680.)));
    test.update(|w, cx| {
        panel.update(cx, |panel, _| panel.adding = true);
        show_dialog(panel.clone(), &dialog::ShowDialog, w, cx);
    });
    test.run_until_parked();
    test.update(|w, cx| {
        w.draw(cx).clear(cx);
        let close = ElementId::from("account-dialog-close");
        assert!(
            accessibility_snapshots(w)
                .iter()
                .any(|node| node.path().last() == Some(&close))
        );
    });
    let placeholder = test.debug_bounds("account-methods-loading").unwrap();
    assert!(test.debug_bounds("account-methods").is_none());
    panel.update(&mut test, |panel, cx| {
        let launcher = LauncherId::new("b50ad385-829d-3141-a216-7e7d7539ba7f".parse().unwrap());
        panel.snapshot = Some(AccountSnapshot::new(vec![], launcher, vec![], None));
        cx.notify();
    });
    test.run_until_parked();
    test.update(|w, cx| w.draw(cx).clear(cx));
    assert!(test.debug_bounds("account-methods-loading").is_none());
    assert_eq!(
        test.debug_bounds("account-methods").unwrap().size,
        placeholder.size
    );
    app.quit();
    Ok(())
}

#[test]
fn an_empty_launcher_has_no_launch_identity() {
    let launcher = LauncherId::new("b50ad385-829d-3141-a216-7e7d7539ba7f".parse().unwrap());
    let snapshot = AccountSnapshot::new(
        vec![LauncherAccount::new(launcher, None)],
        launcher,
        vec![],
        None,
    );

    let root = tempfile::tempdir().unwrap();
    let lifecycle = DesktopLifecycle::start().unwrap();
    let service = for_root(DataDir::isolated(root.path()).unwrap(), &lifecycle.events());
    assert!(launch_player(&snapshot, &service, None).is_none());
}

#[test]
fn a_saved_offline_player_keeps_its_launcher_scope_at_launch() {
    let launcher = LauncherId::new("ac623055-ddf7-4b0c-bf84-add27126654f".parse().unwrap());
    let id = AccountId::Offline("b50ad385-829d-3141-a216-7e7d7539ba7f".parse().unwrap());
    let snapshot = AccountSnapshot::new(
        vec![LauncherAccount::new(launcher, Some("Local".into()))],
        launcher,
        vec![Account::new(id, "Saved".into(), None, None)],
        Some(id),
    );
    let root = tempfile::tempdir().unwrap();
    let lifecycle = DesktopLifecycle::start().unwrap();
    let service = for_root(DataDir::isolated(root.path()).unwrap(), &lifecycle.events());
    let (name, player) = launch_player(&snapshot, &service, None).unwrap();
    assert_eq!(name, "Saved");
    assert!(
        matches!(player, Player::Saved { key, .. } if key.launcher() == launcher && key.id() == id)
    );
}

struct Roots(mpsc::Sender<RootScope>);

impl PostHook<AccountSessionApplied> for Roots {
    async fn after(
        &self,
        event: &EventEnvelope<AccountSessionApplied>,
        _: DispatchOutcome,
    ) -> Result<(), CallbackError> {
        if let AccountSessionApplied::RootChanged { root } = *event.payload() {
            self.0.send(root).unwrap();
        }
        Ok(())
    }
}

#[test]
fn account_root_observes_successful_snapshots_only_for_this_session() {
    let lifecycle = DesktopLifecycle::start().unwrap();
    let events = lifecycle.events();
    let fixture = tempfile::tempdir().unwrap();
    let left = DataDir::isolated(fixture.path().join("left")).unwrap();
    let right = DataDir::isolated(fixture.path().join("right")).unwrap();
    let left_root = root_scope(left.identity(), &events);
    let right_root = root_scope(right.identity(), &events);
    assert_eq!(left_root, root_scope(left.identity(), &lifecycle.events()));
    let deadline = Duration::from_secs(5);
    let (sender, observed) = mpsc::channel();
    let _observer = events
        .register(
            EventScope::System,
            Registration::post_hook(
                CallbackOptions::new("applied-account-root-test", 0, deadline),
                Roots(sender),
            ),
        )
        .unwrap();
    let launcher = LauncherId::new("ac623055-ddf7-4b0c-bf84-add27126654f".parse().unwrap());
    let next = || Some(AccountSnapshot::new(vec![], launcher, vec![], None));
    let mut snapshot = None;
    let mut session = AccountRootSession::default();
    for (value, root, loaded) in [
        (next(), left_root, true),
        (next(), left_root, true),
        (None, right_root, true),
        (next(), right_root, false),
        (next(), right_root, true),
        (next(), left_root, true),
    ] {
        let slot = AccountRootSession::reserve_snapshot(&events).unwrap();
        accept_account_snapshot(value, &mut snapshot, &mut session, root, loaded, slot);
    }
    for root in [left_root, right_root, left_root] {
        assert_eq!(observed.recv_timeout(deadline).unwrap(), root);
    }
    assert!(observed.try_recv().is_err());
    assert!(!left.identity().exists());
    assert!(!right.identity().exists());
}
