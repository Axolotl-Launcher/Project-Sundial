// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use axlauncher_storage::DataDir;
use gpui::TestAppContext;

#[test]
fn home_runs_one_follow_up_when_directory_checks_overlap() -> gpui::Result<()> {
    let root = crate::test_tempfile::tempdir()?;
    let data = DataDir::isolated(root.path())?.with_isolated_accounts();
    let (snapshot, _lifecycle) = axlauncher_core::host_bootstrap::start(Ok(data))?;
    let app = TestAppContext::single();
    let (mut window, view) =
        crate::panel::home::home_window(&app, crate::Startup::from_snapshot(snapshot))?;
    view.update(&mut window, |view, cx| {
        assert!(view.home_page_is_open());
        view.instances.begin_directory_check(|_| Task::ready(()));
        view.check_instance_directories(cx);
        view.check_instance_directories(cx);
        view.finish_directory_check(Ok(Vec::new()), cx);
        assert!(view.instances.checking_directories());
        view.finish_directory_check(Ok(Vec::new()), cx);
        assert!(!view.instances.checking_directories());
    });
    app.quit();
    Ok(())
}
