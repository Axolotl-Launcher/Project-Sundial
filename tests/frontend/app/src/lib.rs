// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::sync::mpsc;

use axlauncher_core::desktop::{
    events::DesktopEvents,
    instance_discovery::discover_roots,
    instance_settings::{self, EditCancellation, InstanceTarget},
    settings::SettingsSnapshot,
};
use axlauncher_state::profile::{self, Game};
use axlauncher_storage::{DataDir, DataPath};

use super::*;

struct ImageProbe {
    images: axlauncher_content_render::ContentImages,
    url: String,
    loaded: Option<std::sync::Weak<axlauncher_ui::RenderImage>>,
}

impl axlauncher_ui::Render for ImageProbe {
    fn render(
        &mut self,
        window: &mut axlauncher_ui::Window,
        cx: &mut axlauncher_ui::Context<'_, Self>,
    ) -> impl axlauncher_ui::IntoElement {
        if self.loaded.is_none() {
            self.loaded = self
                .images
                .load(&self.url, window, cx)
                .map(|image| std::sync::Arc::downgrade(&image));
        }
        axlauncher_ui::div()
    }
}

pub(crate) fn watch_image(
    app: &mut gpui::TestAppContext,
    images: axlauncher_content_render::ContentImages,
    url: String,
) -> std::sync::Weak<axlauncher_ui::RenderImage> {
    let (probe, window) = app.add_window_view(|_, _| ImageProbe {
        images,
        url,
        loaded: None,
    });
    window.update(|w, cx| w.draw(cx).clear(cx));
    window.run_until_parked();
    window.update(|w, cx| w.draw(cx).clear(cx));
    app.read(|cx| probe.read(cx).loaded.clone().unwrap())
}

#[test]
fn a_second_start_loads_every_bundled_weight_without_decoding() -> std::io::Result<()> {
    let root = tempfile::tempdir()?;
    let startup = Loaded {
        paths: Some(DataDir::isolated(root.path())?.into()),
        settings: None,
        notice: None,
    };
    let ((), faces) = prepare_ui(
        || startup.load_fonts(fonts::DIGESTS, fonts::decode_into),
        || (),
    )?;
    assert_eq!(faces.len(), fonts::DIGESTS.len());
    for face in faces {
        assert!(!face?.is_empty());
    }
    let cached = startup.load_fonts(fonts::DIGESTS, |_| {
        Err(std::io::Error::other("unexpected font decompression"))
    })?;
    assert_eq!(cached.len(), fonts::DIGESTS.len());
    for face in cached {
        assert!(!face?.is_empty());
    }
    Ok(())
}

#[test]
fn desktop_preparation_overlaps_main_thread_setup_and_preserves_font_errors() {
    let main = std::thread::current().id();
    let (started, worker) = mpsc::channel();
    let (created, ready) = mpsc::channel();
    let timeout = std::time::Duration::from_secs(5);
    let (thread, faces) = prepare_ui(
        move || {
            started.send(std::thread::current().id()).unwrap();
            ready.recv_timeout(timeout).unwrap();
            Ok(FontFaces::Err(io::ErrorKind::InvalidData.into()))
        },
        || {
            let worker = worker.recv_timeout(timeout).unwrap();
            assert_eq!(std::thread::current().id(), main);
            created.send(()).unwrap();
            worker
        },
    )
    .unwrap();
    assert_ne!(thread, main);
    assert_eq!(faces.err().unwrap().kind(), std::io::ErrorKind::InvalidData);
}

#[test]
fn desktop_startup_errors_survive_the_handoff_without_opening_a_window() {
    let error = DesktopEventStartupError::Runtime;
    let result = prepare_ui(|| load_desktop(Err(error)), || ());
    let Err(failure) = result else {
        panic!("startup should fail")
    };
    assert_eq!(
        failure
            .get_ref()
            .unwrap()
            .downcast_ref::<DesktopEventStartupError>(),
        Some(&error)
    );
}

pub(crate) fn commit_profile_rename(data: &DataDir, events: &DesktopEvents, name: &str) {
    let profiles = data.path(DataPath::Profiles);
    let directory = profile::create(profiles, "Original", Game::new("1.21.11")).unwrap();
    let discovery = profile::discover(profiles);
    let entry = discovery
        .instances
        .iter()
        .find(|entry| entry.directory == directory)
        .unwrap();
    let target = InstanceTarget::new(entry, data);
    instance_settings::rename(data, events, &target, name, &EditCancellation::default()).unwrap();
}

pub(crate) fn scan_instances(
    paths: Option<&DataDir>,
    settings: Option<&SettingsSnapshot>,
) -> Vec<(InstanceRoot, InstanceDiscovery)> {
    discover_roots(paths, SettingsSnapshot::instance_roots(settings))
}

pub(crate) fn enable_standard_balanced_motion(cx: &mut axlauncher_ui::App) {
    axlauncher_ui::mode::set_mode(cx, axlauncher_mode::Mode::Balanced);
    axlauncher_ui::mode::set_motion_preference(cx, axlauncher_mode::MotionPreference::Standard);
}

pub(crate) fn enable_reduced_motion(cx: &mut axlauncher_ui::App) {
    axlauncher_ui::mode::set_mode(cx, axlauncher_mode::Mode::Balanced);
    axlauncher_ui::mode::set_motion_preference(cx, axlauncher_mode::MotionPreference::Reduced);
}

#[test]
fn app_exit_dispatches_shutdown_before_the_final_log_flush() {
    let mut lifecycle = DesktopLifecycle::start().unwrap();
    let events = lifecycle.events();
    let reaper = lifecycle.begin_shutdown().unwrap();
    let (flushed, flushed_rx) = mpsc::channel();

    finish_app_exit(reaper, move || {
        assert_eq!(
            events
                .trace()
                .iter()
                .filter(|record| {
                    record.event.kind.payload_type.ends_with("::LifecycleEvent")
                        && matches!(
                            record.outcome,
                            axlauncher_event::TraceOutcome::Dispatched(_)
                        )
                })
                .count(),
            2
        );
        flushed.send(()).unwrap();
    });

    assert_eq!(flushed_rx.try_recv(), Ok(()));
}

#[test]
fn pending_workspace_move_opens_the_main_window_after_in_memory_font_setup() -> gpui::Result<()> {
    use axlauncher_state::locations::{WorkspaceAction, WorkspaceChange, update_locations};
    use axlauncher_storage::RunMode;
    use gpui::TestAppContext;

    let temp = tempfile::tempdir()?;
    let config = temp.path().join("launcher");
    let from = config.join(".axolotl");
    let to = temp.path().join("next workspace");
    let data = DataDir::from_resolved_roots(
        RunMode::Installed,
        config.clone(),
        from.clone(),
        config.join("cache"),
        temp.path().join("tmp"),
    )?;
    std::fs::create_dir_all(from.join("profiles"))?;
    update_locations(&data, |locations| {
        locations.change_workspace(WorkspaceChange::Request {
            from,
            to: to.clone(),
            action: WorkspaceAction::Move,
        });
        Ok(())
    })?;
    let (app, (snapshot, lifecycle, faces)) = prepare_ui(
        move || load_desktop(axlauncher_core::host_bootstrap::start(Ok(data))),
        TestAppContext::single,
    )?;
    let client = snapshot.relocation.unwrap();
    assert!(snapshot.state.paths.is_none());
    assert_eq!(faces.as_ref().unwrap().len(), fonts::DIGESTS.len());
    let lifecycle = Rc::new(RefCell::new(lifecycle));
    axlauncher_ui::test_window!(&app, |cx| Palette::Dark.install_with_fonts(cx, faces));
    app.update(|cx| {
        workspace_relocation::open(
            cx,
            client,
            &snapshot.events,
            lifecycle.clone(),
            Rc::new(|| {}),
            None,
        );
    });
    let initial = wait_for_first_window(&app);
    wait_for_relocated_main_window(&app, initial);
    assert!(to.join("profiles").is_dir());
    app.quit();
    Ok(())
}

fn wait_for_first_window(app: &gpui::TestAppContext) -> gpui::AnyWindowHandle {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    loop {
        app.dispatcher.tick(false);
        if let Some(window) = app.read(|cx| cx.windows().first().copied()) {
            return window;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "workspace relocation window did not open"
        );
    }
}

fn wait_for_relocated_main_window(app: &gpui::TestAppContext, initial: gpui::AnyWindowHandle) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    loop {
        app.run_until_parked();
        let windows = app.read(|cx| cx.windows());
        if windows.len() == 1 && windows[0] != initial {
            return;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "workspace move did not reach the main window"
        );
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}
