// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::super::tests::rooms_window;
use super::*;
use axlauncher_core::desktop::accounts::{
    self, SignInCommit,
    external::{Command, Outcome},
};
use gpui::TestAppContext;

fn previous_login(events: &DesktopEvents) -> gpui::Result<ConnectionId> {
    let root = crate::test_tempfile::tempdir()?;
    let data = axlauncher_storage::DataDir::isolated(root.path())?.with_isolated_accounts();
    let path = axlauncher_storage::AccountPaths::for_data(&data)?.document();
    std::fs::create_dir_all(path.parent().unwrap())?;
    let document = serde_json::json!({
        "schema_version": 5, "revision": 1, "minecraft": {"accounts": []},
        "external": {"sakurafrp": {
            "user_id": "previous", "name": "Guest", "expires": 1, "restricted": false,
            "credential": "49c272bc-b7b0-469b-9b89-d62109c529b1",
            "generation": "ace00aa9-fa21-49c4-b59e-c7396c6bc0c2"
        }}
    });
    std::fs::write(path, document.to_string())?;
    let service = accounts::for_root(data, events);
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let result = runtime.block_on(service.external(Command::List, &SignInCommit::default()))?;
    let Outcome::Connections(rows) = result else {
        unreachable!()
    };
    Ok(rows[0].id.unwrap())
}

#[test]
fn a_late_login_cannot_restore_the_previous_node_after_sign_out() -> gpui::Result<()> {
    let root = crate::test_tempfile::tempdir()?;
    let data = axlauncher_storage::DataDir::isolated(root.path())?.with_isolated_accounts();
    let (snapshot, _lifecycle) = axlauncher_core::host_bootstrap::start(Ok(data))?;
    let old = previous_login(&snapshot.events)?;
    let app = TestAppContext::single();
    let (mut window, view) = rooms_window(&app, crate::Startup::from_snapshot(snapshot))?;
    let panel = app.read(|cx| view.read(cx).rooms.clone());
    panel.update_in(&mut window, |panel, _, cx| {
        panel.selected = Some((old, 1));
        panel.protected = false;
        panel.problem = Some(Failure::Login);
        panel.observe_sakura(None);
        panel.room_signed_in(old, cx);
        assert!(panel.selected.is_none());
        assert!(panel.protected);
        assert_eq!(panel.problem, Some(Failure::Login));
        assert!(!panel.node_request);
    });
    app.quit();
    Ok(())
}
