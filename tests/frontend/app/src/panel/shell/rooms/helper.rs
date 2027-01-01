// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::super::tests::rooms_window;
use super::*;
use futures::channel::oneshot;
use gpui::TestAppContext;

#[test]
fn replacing_a_chooser_drops_its_callback_and_keeps_the_provider() -> gpui::Result<()> {
    let root = crate::test_tempfile::tempdir()?;
    let data = axlauncher_storage::DataDir::isolated(root.path())?.with_isolated_accounts();
    let (snapshot, _lifecycle) = axlauncher_core::host_bootstrap::start(Ok(data))?;
    let app = TestAppContext::single();
    let (mut window, view) = rooms_window(&app, crate::Startup::from_snapshot(snapshot))?;
    let panel = app.read(|cx| view.read(cx).rooms.clone());
    let (old, pending) = oneshot::channel();
    panel.update_in(&mut window, |panel, w, cx| {
        panel.pick_helper(Provider::Terracotta, async { pending.await.unwrap() }, cx);
        let selected = std::future::ready(Ok(Some(PathBuf::from("new"))));
        panel.pick_helper(Provider::Terracotta, selected, cx);
        panel.change_provider(Provider::Sakura, w, cx);
    });
    app.run_until_parked();
    assert!(old.send(Ok(Some(PathBuf::from("old")))).is_err());
    panel.update_in(&mut window, |panel, _, cx| {
        assert_eq!(panel.terra.as_deref(), Some(std::path::Path::new("new")));
        assert!(panel.frpc.is_none());
        panel.accept_helper(Provider::Sakura, Ok(None), cx);
        assert!(panel.problem.is_none());
    });
    app.quit();
    Ok(())
}
