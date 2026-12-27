// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Axolotl-2.0 desktop views and window wiring.
//!
//! This crate owns the root view platform shells open, and is the only crate
//! that combines `axlauncher_core` with `axlauncher_ui`. State lives here in
//! GPUI entities; components stay stateless recipes.

use std::cell::{Cell, RefCell};
use std::io;
use std::rc::Rc;
use std::thread::JoinHandle;

use axlauncher_core::desktop::bootstrap::StartupSnapshot;
use axlauncher_core::desktop::content::ContentClient;
use axlauncher_core::desktop::events::{
    DesktopEventStartupError, DesktopEvents, DesktopLifecycle, Stage, StageStatus,
};
use axlauncher_core::desktop::instance_model::{InstanceDiscovery, InstanceRoot};
use axlauncher_core::desktop::modpacks::ModpackClient;
use axlauncher_core::desktop::settings::{
    SETTINGS_SCHEMA_VERSION, SettingsClient, SettingsOriginView, ThemeChoice,
};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{Bounds, Palette, WindowBounds, WindowOptions, fonts, kit, px, size};

use crate::i18n::tr;

mod byte_size;
mod content_cart;
mod discover;
mod event_subscriptions;
mod i18n;
mod installation_progress;
mod launches;
mod modpacks;
mod panel;
mod project_content;
mod ui_scheduler;
mod workspace_relocation;

use panel::RootView;

// Cargo Shear scans imports inside the crate but misses the mirrored tests.
#[cfg(test)]
use tempfile as test_tempfile;
#[cfg(test)]
use zip as test_zip;

const WINDOW_WIDTH: f32 = 1080.;
const WINDOW_HEIGHT: f32 = 820.;
const WINDOW_MIN_WIDTH: f32 = 720.;
const WINDOW_MIN_HEIGHT: f32 = 560.;
const APP_ID: &str = "com.axolotl.axlauncher";
const DISPLAY_NAME: &str = "Axolotl 2";

pub(crate) use axlauncher_core::desktop::bootstrap::StartupState as Loaded;

#[cfg(test)]
pub(crate) use tests::{commit_profile_rename, scan_instances};

pub(crate) struct Startup {
    pub(crate) palette: Palette,
    pub(crate) loaded: Loaded,
    pub(crate) instances: Vec<(InstanceRoot, InstanceDiscovery)>,
    pub(crate) events: DesktopEvents,
    pub(crate) settings: Option<SettingsClient>,
    pub(crate) modpacks: ModpackClient,
    pub(crate) content: ContentClient,
}

impl Startup {
    fn from_snapshot(snapshot: StartupSnapshot) -> Self {
        let palette = snapshot
            .state
            .settings
            .as_ref()
            .map(|settings| palette_for(settings.theme()))
            .unwrap_or(Palette::Dark);
        Self {
            palette,
            loaded: snapshot.state,
            instances: snapshot.instances,
            events: snapshot.events,
            settings: snapshot.settings,
            modpacks: snapshot.modpacks,
            content: snapshot.content,
        }
    }
}

type FontFaces = std::io::Result<Vec<Vec<u8>>>;

/// Prepared on the main thread before the host hands off its lifecycle.
pub struct PreparedDesktop {
    app: kit::Application,
    snapshot: StartupSnapshot,
    faces: FontFaces,
}

/// Run the host's bootstrap and font preparation alongside platform creation.
/// GPUI stays on the calling thread and no window opens until both are ready.
pub fn prepare(
    start: impl FnOnce() -> Result<(StartupSnapshot, DesktopLifecycle), DesktopEventStartupError> + Send,
) -> io::Result<(PreparedDesktop, DesktopLifecycle)> {
    let (app, (snapshot, lifecycle, faces)) = prepare_ui(
        || load_desktop(start()),
        || {
            kit::application()
                .with_assets(axlauncher_ui::LauncherAssets)
                .with_quit_mode(kit::QuitMode::LastWindowClosed)
        },
    )?;
    Ok((
        PreparedDesktop {
            app,
            snapshot,
            faces,
        },
        lifecycle,
    ))
}

fn load_desktop(
    startup: Result<(StartupSnapshot, DesktopLifecycle), DesktopEventStartupError>,
) -> io::Result<(StartupSnapshot, DesktopLifecycle, FontFaces)> {
    let (snapshot, lifecycle) = startup.map_err(io::Error::other)?;
    let faces = snapshot.state.load_fonts(fonts::DIGESTS, fonts::decode);
    Ok((snapshot, lifecycle, faces))
}

fn prepare_ui<T, S: Send>(
    load: impl FnOnce() -> io::Result<S> + Send,
    create: impl FnOnce() -> T,
) -> io::Result<(T, S)> {
    // Borrow the job so a failure to spawn leaves it available for synchronous startup.
    let mut job = Some(load);
    let (app, result) = std::thread::scope(|scope| {
        let worker = std::thread::Builder::new()
            .name("desktop-startup".into())
            .spawn_scoped(scope, || job.take().map(|load| load()));
        let app = create();
        (app, worker.map(|worker| worker.join()))
    });
    let loaded = match result {
        Ok(result) => result.ok().flatten(),
        Err(error) => {
            tracing::warn!(%error, "Preparing the desktop on the main thread");
            job.map(|load| load())
        }
    };
    let loaded = loaded.ok_or_else(|| io::Error::other("Desktop preparation panicked"))??;
    Ok((app, loaded))
}

/// Opens the Axolotl-2.0 window and runs the GPUI event loop.
pub fn run(
    desktop: PreparedDesktop,
    lifecycle: Rc<RefCell<DesktopLifecycle>>,
    shutdown: Rc<Cell<Option<JoinHandle<()>>>>,
    flush_logs: impl Fn() + 'static,
) {
    let PreparedDesktop {
        app,
        mut snapshot,
        faces,
    } = desktop;
    let relocation = snapshot.relocation.take();
    let startup = Startup::from_snapshot(snapshot);
    let flush_logs: Rc<dyn Fn()> = Rc::new(flush_logs);
    let running = Rc::clone(&lifecycle);
    let on_quit = Rc::clone(&shutdown);
    let window_flush = Rc::clone(&flush_logs);

    app.on_open_urls(open_links);
    app.run(move |cx| {
        let stopping = Rc::clone(&running);
        let quit_flush = Rc::clone(&flush_logs);
        cx.on_app_quit(move |cx| stop_workers(cx, &stopping, &on_quit, &quit_flush))
            .detach();
        startup.palette.install_with_fonts(cx, faces);
        i18n::set_language(
            startup
                .loaded
                .settings
                .as_ref()
                .map(|settings| settings.launcher_language())
                .unwrap_or_default(),
            cx,
        );
        if let Some(relocation) = relocation {
            workspace_relocation::open(
                cx,
                relocation,
                &startup.events,
                Rc::clone(&running),
                Rc::clone(&window_flush),
            );
        } else {
            open_main_window(cx, startup, running, window_flush, None);
        }
    });
}

fn open_links(links: Vec<String>) {
    for link in links {
        if !axlauncher_core::desktop::accounts::external::forward_callback(&link) {
            tracing::debug!("Ignored an unrecognized or expired application link");
        }
    }
}

/// AppKit may exit without returning from the event loop. Hide the UI before its final wait.
fn stop_workers(
    cx: &kit::App,
    lifecycle: &RefCell<DesktopLifecycle>,
    shutdown: &Cell<Option<JoinHandle<()>>>,
    flush_logs: &Rc<dyn Fn()>,
) -> impl Future<Output = ()> + use<> {
    let reaper = lifecycle.borrow_mut().begin_shutdown();
    let native_quit = if cfg!(target_os = "macos") {
        cx.hide();
        reaper
    } else {
        if let Some(reaper) = reaper {
            shutdown.set(Some(reaper));
        }
        None
    };
    let flush_logs = Rc::clone(flush_logs);
    async move {
        if let Some(reaper) = native_quit {
            finish_app_exit(Some(reaper), || flush_logs());
        }
    }
}

fn wait_for_workers(reaper: JoinHandle<()>) {
    if reaper.join().is_err() {
        tracing::error!("desktop shutdown reaper panicked");
    }
}

fn finish_app_exit(reaper: Option<JoinHandle<()>>, shutdown_logs: impl FnOnce()) {
    if let Some(reaper) = reaper {
        wait_for_workers(reaper);
    }
    tracing::info!("desktop workers stopped");
    shutdown_logs();
}

fn main_window_options(cx: &kit::App) -> WindowOptions {
    let bounds = Bounds::centered(None, size(px(WINDOW_WIDTH), px(WINDOW_HEIGHT)), cx);
    axlauncher_ui::shell_window_options(
        DISPLAY_NAME,
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            window_min_size: Some(size(px(WINDOW_MIN_WIDTH), px(WINDOW_MIN_HEIGHT))),
            app_id: Some(APP_ID.to_owned()),
            #[cfg(target_os = "linux")]
            icon: Some(axlauncher_ui::application_icon()),
            ..Default::default()
        },
    )
}

fn open_main_window(
    cx: &mut kit::App,
    startup: Startup,
    lifecycle: Rc<RefCell<DesktopLifecycle>>,
    flush_logs: Rc<dyn Fn()>,
    previous_window: Option<kit::AnyWindowHandle>,
) {
    let options = main_window_options(cx);
    cx.spawn(async move |cx| {
        let opened = cx.update(|cx| start_main_window(options, cx, startup));
        finish_main_window_opening(cx, opened.await, lifecycle, flush_logs, previous_window);
    })
    .detach();
}

fn start_main_window(
    options: kit::WindowOptions,
    cx: &mut kit::App,
    startup: Startup,
) -> kit::Task<kit::Result<(kit::AnyWindowHandle, kit::Entity<RootView>)>> {
    kit::open_window(options, cx, move |window, cx| {
        cx.new(|cx| RootView::new(startup, window, cx))
    })
}

fn finish_main_window_opening(
    cx: &mut kit::AsyncApp,
    opened: kit::Result<(kit::AnyWindowHandle, kit::Entity<RootView>)>,
    lifecycle: Rc<RefCell<DesktopLifecycle>>,
    flush_logs: Rc<dyn Fn()>,
    previous_window: Option<kit::AnyWindowHandle>,
) {
    let error = match opened {
        Ok(_) => {
            lifecycle
                .borrow_mut()
                .observe(Stage::Ready, StageStatus::Ready);
            if let Some(previous) = previous_window {
                close_previous_window(cx, previous);
            }
            return;
        }
        Err(error) => error,
    };
    tracing::error!(%error, "failed to open the Axolotl-2.0 window");
    let reaper = {
        let mut lifecycle = lifecycle.borrow_mut();
        lifecycle.observe(Stage::Ready, StageStatus::Failed);
        lifecycle.begin_shutdown()
    };
    if let Some(reaper) = reaper {
        finish_app_exit(Some(reaper), || flush_logs());
    }
    cx.update(|cx| cx.quit());
}

fn close_previous_window(cx: &mut kit::AsyncApp, previous: kit::AnyWindowHandle) {
    if let Err(error) = previous.update(cx, |_, window, _| window.remove_window()) {
        tracing::warn!(%error, "could not close the previous window after opening the main window");
    }
}

pub(crate) fn palette_for(theme: ThemeChoice) -> Palette {
    match theme {
        ThemeChoice::Dark => Palette::Dark,
        ThemeChoice::Light => Palette::Light,
    }
}

/// Text for the one settings outcome a user needs to know about at startup.
pub(crate) fn settings_notice(origin: &SettingsOriginView, cx: &kit::App) -> Option<String> {
    match origin {
        SettingsOriginView::Created | SettingsOriginView::Stored => None,
        SettingsOriginView::Quarantined { path } => Some(i18n::interpolate(
            tr(cx, "settings.notice.quarantined"),
            &[("path", &path.display().to_string())],
        )),
        SettingsOriginView::ReadOnlyOtherSchema { found } => Some(i18n::interpolate(
            tr(cx, "settings.notice.read-only"),
            &[
                ("found", &found.to_string()),
                ("supported", &SETTINGS_SCHEMA_VERSION.to_string()),
            ],
        )),
    }
}

#[cfg(test)]
#[path = "../../../tests/frontend/app/src/lib.rs"]
mod tests;
