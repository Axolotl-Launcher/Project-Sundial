use std::{sync::mpsc, time::Duration};

use axlauncher_core::desktop::accounts::{AccountId, AccountKey, AccountSessionApplied};
use axlauncher_core::desktop::events::{DesktopLifecycle, RootScope};
use axlauncher_event::{
    CallbackError, CallbackOptions, DispatchOutcome, EventEnvelope, EventScope, PostHook,
    Registration,
};
use axlauncher_storage::DataDir;

use super::*;

#[cfg(debug_assertions)]
impl AccountsPanel {
    pub(in crate::panel) fn set_test_player(&mut self, name: &str) {
        let id = AccountId::Offline("b50ad385-829d-3141-a216-7e7d7539ba7f".parse().unwrap());
        let key = AccountKey::new(id.uuid(), id);
        let player = Account::new(key, name.into(), None, None);
        self.snapshot = Some(AccountSnapshot::new(1, vec![player], Some(key)));
    }
}

#[cfg(debug_assertions)]
#[test]
fn pending_sign_in_methods_keep_the_row_size_and_close_button() -> gpui::Result<()> {
    use axlauncher_ui::{
        ElementId, Palette, WindowOptions, accessibility_snapshots, kit, px, size,
    };
    use gpui::{TestAppContext, VisualTestContext};

    let lifecycle = DesktopLifecycle::start()?;
    let app = TestAppContext::single();
    let __events_23 = lifecycle.events();
    let (handle, panel) = axlauncher_ui::test_window!(&app, |cx| {
        Palette::Dark.install(cx);
        cx.set_reduce_motion(true);
        kit::open_window(WindowOptions::default(), cx, move |window, cx| {
            cx.new(|cx| AccountsPanel::new(None, None, __events_23, window, cx))
        })
    })?;
    let mut test = VisualTestContext::from_window(handle, &app);
    test.simulate_resize(size(px(720.), px(680.)));
    test.update(|w, cx| {
        panel.update(cx, |panel, _| {
            panel.error = None;
            panel.adding = true;
        });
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
        panel.snapshot = Some(AccountSnapshot::new(0, vec![], None));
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

#[cfg(debug_assertions)]
#[test]
fn sign_in_controls_keep_room_for_outward_focus_rings() -> gpui::Result<()> {
    use axlauncher_ui::{Palette, WindowOptions, kit, px, size};
    use gpui::{TestAppContext, VisualTestContext};

    let lifecycle = DesktopLifecycle::start()?;
    let app = TestAppContext::single();
    let __events_74 = lifecycle.events();
    let (handle, panel) = axlauncher_ui::test_window!(&app, |cx| {
        Palette::Dark.install(cx);
        cx.set_reduce_motion(true);
        kit::open_window(WindowOptions::default(), cx, move |window, cx| {
            cx.new(|cx| AccountsPanel::new(None, None, __events_74, window, cx))
        })
    })?;
    let mut test = VisualTestContext::from_window(handle, &app);
    test.simulate_resize(size(px(1250.), px(950.)));
    test.update(|w, cx| {
        panel.update(cx, |panel, _| {
            panel.error = None;
            panel.snapshot = Some(AccountSnapshot::new(0, vec![], None));
            panel.adding = true;
        });
        show_dialog(panel.clone(), &dialog::ShowDialog, w, cx);
    });
    test.run_until_parked();
    test.update(|w, cx| {
        w.draw(cx).clear(cx);
    });
    let body = test.debug_bounds("quiet-dialog-body").unwrap();
    let close = test.debug_bounds("account-dialog-close").unwrap();
    let microsoft = test.debug_bounds("add-microsoft-account").unwrap();
    assert!(close.top() - body.top() >= px(3.));
    assert!(body.bottom() - microsoft.bottom() >= px(3.));
    app.quit();
    Ok(())
}

#[test]
fn an_empty_store_has_no_launch_identity() {
    let snapshot = AccountSnapshot::new(0, vec![], None);
    let root = tempfile::tempdir().unwrap();
    let lifecycle = DesktopLifecycle::start().unwrap();
    let service = for_root(DataDir::isolated(root.path()).unwrap(), &lifecycle.events());
    assert!(launch_player(&snapshot, &service, None).is_none());
}

#[test]
fn a_saved_offline_player_keeps_its_record_id_at_launch() {
    let id = AccountId::Offline("b50ad385-829d-3141-a216-7e7d7539ba7f".parse().unwrap());
    let record = "ac623055-ddf7-4b0c-bf84-add27126654f".parse().unwrap();
    let key = AccountKey::new(record, id);
    let snapshot = AccountSnapshot::new(
        1,
        vec![Account::new(key, "Saved".into(), None, None)],
        Some(key),
    );
    let root = tempfile::tempdir().unwrap();
    let lifecycle = DesktopLifecycle::start().unwrap();
    let service = for_root(DataDir::isolated(root.path()).unwrap(), &lifecycle.events());
    let (name, player) = launch_player(&snapshot, &service, None).unwrap();
    assert_eq!(name, "Saved");
    assert!(
        matches!(player, Player::Saved { key, .. } if key.record() == record && key.id() == id)
    );
}

struct Roots(mpsc::Sender<RootScope>);

impl PostHook<AccountSessionApplied> for Roots {
    async fn after(
        &self,
        event: &EventEnvelope<AccountSessionApplied>,
        _: DispatchOutcome,
    ) -> Result<(), CallbackError> {
        if let AccountSessionApplied::Initialized { root, .. } = *event.payload() {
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
    let left_root = for_root(left.clone(), &events).root();
    let right_root = for_root(right.clone(), &events).root();
    assert_eq!(
        left_root,
        for_root(left.clone(), &lifecycle.events()).root()
    );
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
    let next = || Some(AccountSnapshot::new(0, vec![], None));
    let mut snapshot = None;
    let mut session = AccountRootSession::default();
    for (value, root) in [
        (next(), left_root),
        (next(), left_root),
        (None, right_root),
        (next(), right_root),
        (next(), left_root),
    ] {
        let slot = AccountRootSession::reserve_snapshot(&events).unwrap();
        accept_account_snapshot(value, &mut snapshot, &mut session, root, slot);
    }
    for root in [left_root, right_root, left_root] {
        assert_eq!(observed.recv_timeout(deadline).unwrap(), root);
    }
    assert!(observed.try_recv().is_err());
    let slot = AccountRootSession::reserve_snapshot(&events).unwrap();
    snapshot = Some(AccountSnapshot::new(4, vec![], None));
    accept_account_snapshot(next(), &mut snapshot, &mut session, left_root, slot);
    assert_eq!(snapshot.unwrap().revision(), 4);
    assert!(!left.identity().exists());
    assert!(!right.identity().exists());
}

#[test]
fn quitting_during_the_initial_read_releases_account_event_capacity() -> gpui::Result<()> {
    use axlauncher_ui::{Palette, WindowOptions, kit};
    use gpui::TestAppContext;

    let directory = tempfile::tempdir()?;
    let data = DataDir::isolated(directory.path())?.with_isolated_accounts();
    let lock = axlauncher_storage::AccountPaths::for_data(&data)?.lock()?;
    let root = DataRoot::from(data);
    let mut lifecycle = DesktopLifecycle::start()?;
    let app = TestAppContext::single();
    let __events_208 = lifecycle.events();
    let (_, panel) = axlauncher_ui::test_window!(&app, |cx| {
        Palette::Dark.install(cx);
        kit::open_window(WindowOptions::default(), cx, move |window, cx| {
            cx.new(|cx| AccountsPanel::new(Some(&root), None, __events_208, window, cx))
        })
    })?;
    app.run_until_parked();
    app.update(|cx| assert!(panel.read(cx).pending_snapshot.is_some()));
    app.quit();
    drop(lock);
    let shutdown = lifecycle.begin_shutdown().unwrap();
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    while !shutdown.is_finished() {
        assert!(
            std::time::Instant::now() < deadline,
            "account shutdown stalled"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    shutdown.join().unwrap();
    drop(panel);
    Ok(())
}
