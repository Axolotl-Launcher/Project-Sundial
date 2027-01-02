// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

#[cfg(feature = "dev-tools")]
use axlauncher_core::desktop::downloads::debug;
use axlauncher_core::desktop::events::DesktopLifecycle;
use axlauncher_core::desktop::installation::{InstallRequest, InstallTarget};
use axlauncher_core::desktop::settings::SettingsSnapshot;
use axlauncher_state::profile::Game;
use axlauncher_storage::DataDir;
use axlauncher_ui::{WindowOptions, kit};
use gpui::TestAppContext;

use super::*;

#[test]
fn opening_downloads_projects_finished_production_installs_without_restarting_them() {
    let lifecycle = DesktopLifecycle::start().unwrap();
    let events = lifecycle.events();
    let root = tempfile::tempdir().unwrap();
    let data = DataDir::isolated(root.path()).unwrap();
    let target = InstallTarget::for_game(&Game::new("1.21.11")).unwrap();
    let request = InstallRequest::new(
        &data,
        target,
        SettingsSnapshot::download_options(None),
        &events,
    )
    .unwrap();
    assert!(request.install(root.path()).is_err());
    let app = TestAppContext::single();
    let (mut window, panel) = open_panel(&app, &events);
    app.update(|cx| panel.update(cx, observe_finished_task));
    window.simulate_resize(axlauncher_ui::size(
        axlauncher_ui::px(1128.),
        axlauncher_ui::px(720.),
    ));
    app.update(|cx| {
        panel.update(cx, |view, cx| {
            view.toggle_history(cx);
            view.sources.push(downloads::SourceStatus {
                name: downloads::SourceName::Mcim,
                state: downloads::SourceState::Ready,
                latency: None,
                bytes_per_second: None,
            });
        })
    });
    exercise_toggles(&app, &mut window);
    app.update(|cx| {
        panel.update(cx, |view, cx| {
            view.set_visible(false, cx);
            view.set_visible(true, cx);
        })
    });
    window.update(|window, cx| window.draw(cx).clear(cx));
    app.executor()
        .advance_clock(axlauncher_ui::motion::SWAP_DURATION);
    window.update(|window, cx| window.draw(cx).clear(cx));
    assert!(window.debug_bounds("download-stages").is_none());
    app.quit();
}

fn observe_finished_task(view: &mut DownloadsPanel, cx: &mut Context<'_, DownloadsPanel>) {
    view.set_visible(true, cx);
    assert!(view.sampler.is_none());
    assert!(view.sources.is_empty());
    let id = view.tasks.first().unwrap().id();
    view.set_visible(false, cx);
    view.show_tasks(Some(id), cx);
    assert_eq!(view.pending_scroll, Some(id));
    view.set_visible(true, cx);
    assert!(view.pending_scroll.is_none());
    view.show_tasks(Some(id), cx);
    assert!(view.pending_scroll.is_none());
    view.show_tasks(None, cx);
    assert!(view.history);
    let task = view.tasks.first().unwrap();
    assert_eq!(task.state(), TaskState::Failed);
    assert!(!task.cancellable());
    view.cancel_task(task.id(), cx);
    assert_eq!(view.tasks.first().unwrap().state(), TaskState::Failed);
}

#[cfg(feature = "dev-tools")]
#[test]
fn opening_downloads_projects_existing_tasks_and_can_cancel_a_running_task() {
    let lifecycle = DesktopLifecycle::start().unwrap();
    let events = lifecycle.events();
    let root = tempfile::tempdir().unwrap();
    let data = DataDir::isolated(root.path()).unwrap().into();
    let center = events.download_center();
    let (old, previous) = debug::probe(
        &center,
        &data,
        &SettingsSnapshot::download_options(None),
        "Previous",
        "http://127.0.0.1:1/file".into(),
    )
    .unwrap();
    assert!(center.cancel(old));
    assert!(matches!(previous(), Err(debug::ProbeError::Cancelled)));
    let (id, transfer) = debug::probe(
        &center,
        &data,
        &SettingsSnapshot::download_options(None),
        "Probe",
        "http://127.0.0.1:1/file".into(),
    )
    .unwrap();
    let app = TestAppContext::single();
    let (_window, panel) = open_panel(&app, &events);
    app.update(|cx| {
        panel.update(cx, |view, cx| {
            assert_eq!(view.tasks.len(), 2);
            view.clear_finished(cx);
            assert_eq!(view.tasks.len(), 1);
            assert_eq!(view.tasks[0].id(), id);
            assert!(view.sampler.is_some());
            assert!(view.sources.is_empty());
            view.set_visible(true, cx);
            assert!(view.sample(cx));
            let sample = downloads::SourceStatus {
                name: downloads::SourceName::Mcim,
                state: downloads::SourceState::Ready,
                latency: None,
                bytes_per_second: None,
            };
            view.sources.push(sample);
            view.set_visible(false, cx);
            assert!(view.sources.is_empty());
            assert!(view.sample(cx));
            assert!(view.sources.is_empty());
            view.show_tasks(Some(id), cx);
            view.set_visible(true, cx);
            view.sources.push(sample);
            view.toggle_history(cx);
            assert!(view.sources.is_empty());
            view.toggle_history(cx);
            assert_eq!(view.tasks.first().unwrap().id(), id);
            view.cancel_task(id, cx);
            assert!(view.tasks.first().unwrap().cancelling());
        })
    });
    assert!(matches!(transfer(), Err(debug::ProbeError::Cancelled)));
    app.update(|cx| {
        panel.update(cx, |view, cx| {
            assert!(!view.sample(cx));
            assert!(view.sampler.is_none());
            assert!(view.sources.is_empty());
        })
    });
    assert_eq!(
        center.snapshot().1.first().unwrap().state(),
        TaskState::Cancelled
    );
    app.quit();
}

fn open_panel(
    app: &TestAppContext,
    events: &DesktopEvents,
) -> (
    gpui::VisualTestContext,
    axlauncher_ui::Entity<DownloadsPanel>,
) {
    let events = events.clone();
    let (handle, panel) = axlauncher_ui::test_window!(&app, move |cx| {
        kit::init(cx);
        kit::open_window(WindowOptions::default(), cx, move |_, cx| {
            cx.new(|cx| DownloadsPanel::new(&events, Box::new(|_, _, _, _| None), cx))
        })
    })
    .unwrap();
    (gpui::VisualTestContext::from_window(handle, app), panel)
}

fn exercise_toggles(app: &TestAppContext, window: &mut gpui::VisualTestContext) {
    for (name, selector, visible) in [
        ("toggle-download-sources", "source-latency", false),
        ("toggle-download-sources", "source-latency", true),
        ("toggle-download-stages", "download-stages", false),
        ("toggle-download-stages", "download-stages", true),
        ("toggle-download-stages", "download-stages", false),
    ] {
        let button = window.update(|window, cx| {
            window.draw(cx).clear(cx);
            let id = axlauncher_ui::ElementId::from(name);
            axlauncher_ui::accessibility_snapshots(window)
                .into_iter()
                .find(|node| node.path().contains(&id))
                .unwrap()
                .bounds()
        });
        assert_eq!(window.debug_bounds(selector).is_some(), visible);
        let full_height = window
            .debug_bounds("download-stages")
            .map(|bounds| bounds.size.height);
        window.simulate_click(button.center(), gpui::Modifiers::default());
        window.update(|window, cx| window.draw(cx).clear(cx));
        let half = axlauncher_ui::motion::SWAP_DURATION / 2;
        app.executor().advance_clock(half);
        window.update(|window, cx| window.draw(cx).clear(cx));
        if name == "toggle-download-stages" {
            let height = window.debug_bounds("download-stages").unwrap().size.height;
            assert!(height > axlauncher_ui::px(0.));
            assert!(!visible || height < full_height.unwrap());
        }
        app.executor().advance_clock(half);
    }
    window.update(|window, cx| window.draw(cx).clear(cx));
    assert!(window.debug_bounds("download-stages").is_some());
}
