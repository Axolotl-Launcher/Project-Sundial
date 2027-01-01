// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::super::tests::rooms_window;
use super::*;
use futures::channel::oneshot;
use gpui::TestAppContext;

#[test]
fn confirming_the_same_port_retains_one_poll_until_the_panel_hides() -> gpui::Result<()> {
    let root = crate::test_tempfile::tempdir()?;
    let data = axlauncher_storage::DataDir::isolated(root.path())?.with_isolated_accounts();
    let (snapshot, _lifecycle) = axlauncher_core::host_bootstrap::start(Ok(data))?;
    let app = TestAppContext::single();
    let (mut window, view) = rooms_window(&app, crate::Startup::from_snapshot(snapshot))?;
    let panel = app.read(|cx| view.read(cx).rooms.clone());
    let (send, receive) = oneshot::channel();
    panel.update_in(&mut window, |panel, w, cx| {
        panel.change_role(Role::Host, w, cx);
        panel.set_visible(true, cx);
        panel.manual_port = true;
        panel
            .port
            .update(cx, |input, cx| input.set_value("25565", w, cx));
        panel.confirm_port(cx);
        let port = panel.confirmed_port;
        assert_eq!(port, NonZeroU16::new(25565));
        let poll = cx.spawn(async move |view, cx| {
            let result = receive.await.unwrap();
            view.update(cx, |panel, cx| panel.world_found(port, result, cx))
                .ok();
        });
        panel.discovery.as_mut().unwrap()._task = poll;
        panel.confirm_port(cx);
    });
    app.run_until_parked();
    assert!(!send.is_canceled());
    panel.update_in(&mut window, |panel, _, cx| {
        panel.set_visible(false, cx);
        assert!(panel.discovery.is_none());
        panel.set_visible(true, cx);
        assert_eq!(
            panel.discovery.as_ref().unwrap().port,
            NonZeroU16::new(25565)
        );
    });
    app.run_until_parked();
    assert!(send.send(Err(Failure::Port)).is_err());
    app.quit();
    Ok(())
}
