// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::cell::{Cell, RefCell};
use std::io;
use std::rc::Rc;

use axlauncher_core::BRAND_NAME;
use axlauncher_core::desktop::bootstrap::StartupSnapshot;
use axlauncher_core::desktop::content::ContentClient;
use axlauncher_core::desktop::events::{
    DesktopEventStartupError, DesktopEvents, DesktopLifecycle, DesktopShutdown, Stage, StageStatus,
};
use axlauncher_core::desktop::instance_model::{InstanceDiscovery, InstanceRoot};
use axlauncher_core::desktop::modpacks::ModpackClient;
use axlauncher_core::desktop::settings::{
    AccentPreferences, SETTINGS_SCHEMA_VERSION, SettingsClient, SettingsOriginView, ThemeChoice,
};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{Bounds, Palette, WindowBounds, WindowOptions, fonts, kit, px, size};
#[cfg(target_os = "linux")]
pub use axlauncher_ui::{DropRead, Window as DropWindow, install_drop_reader};

use crate::i18n::tr;

mod byte_size;
mod content_cart;
mod discover;
mod event_subscriptions;
mod features;
mod i18n;
#[path = "panel/drop_import/dialog.rs"]
mod import_dialog;
mod installation_progress;
mod launches;
mod modpacks;
mod panel;
mod project_content;
mod startup_probe;
mod ui_scheduler;
mod workspace_relocation;

use panel::RootView;
pub use startup_probe::StartupProbe;

#[cfg(test)]
use {tempfile as test_tempfile, zip as test_zip};

const WINDOW_WIDTH: f32 = 1260.;
const WINDOW_HEIGHT: f32 = 840.;
const WINDOW_MIN_WIDTH: f32 = 720.;
const WINDOW_MIN_HEIGHT: f32 = 560.;
const APP_ID: &str = "com.axolotl.axlauncher";

pub(crate) use axlauncher_core::desktop::bootstrap::StartupState as Loaded;

#[cfg(test)]
pub(crate) use tests::{
    commit_profile_rename, enable_reduced_motion, enable_standard_balanced_motion, scan_instances,
};

pub(crate) struct Startup {
    pub(crate) loaded: Loaded,
    pub(crate) instances: Vec<(InstanceRoot, InstanceDiscovery)>,
    pub(crate) events: DesktopEvents,
    pub(crate) settings: Option<SettingsClient>,
    pub(crate) modpacks: ModpackClient,
    pub(crate) content: ContentClient,
    pub(crate) mode: axlauncher_mode::ModeSource,
}

impl Startup {
    fn theme(&self) -> ThemeChoice {
        self.loaded
            .settings
            .as_ref()
            .map(|settings| settings.theme())
            .unwrap_or_default()
    }

    fn apply_palette(
        &self,
        window: &kit::Window,
        cx: &mut kit::App,
    ) -> (ThemeChoice, AccentPreferences) {
        let theme = self.theme();
        let accent = self.accent();
        let palette = palette_for(theme, window.appearance());
        if accent_for(accent).install(cx) || Palette::current(cx) != palette {
            palette.apply(cx);
        }
        (theme, accent)
    }

    fn accent(&self) -> AccentPreferences {
        self.loaded
            .settings
            .as_ref()
            .map(|settings| settings.accent())
            .unwrap_or_default()
    }

    fn from_snapshot(snapshot: StartupSnapshot) -> Self {
        Self {
            loaded: snapshot.state,
            instances: snapshot.instances,
            events: snapshot.events,
            settings: snapshot.settings,
            modpacks: snapshot.modpacks,
            content: snapshot.content,
            mode: snapshot.mode,
        }
    }
}

type FontFaces = io::Result<axlauncher_core::desktop::bootstrap::FontFaces<'static>>;

pub struct PreparedDesktop {
    app: kit::Application,
    snapshot: StartupSnapshot,
    faces: FontFaces,
}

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
    let faces = snapshot
        .state
        .load_fonts(fonts::DIGESTS, fonts::decode_into);
    Ok((snapshot, lifecycle, faces))
}

fn prepare_ui<T, S: Send>(
    load: impl FnOnce() -> io::Result<S> + Send,
    create: impl FnOnce() -> T,
) -> io::Result<(T, S)> {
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

pub fn run(
    desktop: PreparedDesktop,
    lifecycle: Rc<RefCell<DesktopLifecycle>>,
    shutdown: Rc<Cell<Option<DesktopShutdown>>>,
    flush_logs: impl Fn() + 'static,
    startup_probe: Option<StartupProbe>,
) {
    let PreparedDesktop {
        app,
        mut snapshot,
        faces,
    } = desktop;
    let relocation = snapshot.relocation.take();
    let startup = Startup::from_snapshot(snapshot);
    let flush_logs: Rc<dyn Fn()> = Rc::new(flush_logs);
    let stopping = Rc::clone(&lifecycle);
    let quit_flush = Rc::clone(&flush_logs);
    let theme = startup.theme();
    let accent = startup.accent();
    let open = move |cx: &mut kit::App| {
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
                lifecycle,
                flush_logs,
                startup_probe,
            );
        } else {
            open_main_window(cx, startup, lifecycle, flush_logs, None, startup_probe);
        }
    };

    app.on_open_urls(open_links);
    app.run(move |cx| {
        cx.on_app_quit(move |cx| stop_workers(cx, &stopping, &shutdown, &quit_flush))
            .detach();
        accent_for(accent).install(cx);
        let ready = palette_for(theme, cx.window_appearance()).install_with_fonts(cx, faces);
        cx.spawn(async move |cx| {
            ready.await;
            cx.update(open);
        })
        .detach();
    });
}

fn open_links(links: Vec<String>) {
    for link in links {
        if !axlauncher_core::desktop::accounts::external::forward_callback(&link) {
            tracing::debug!("Ignored an unrecognized or expired application link");
        }
    }
}

fn stop_workers(
    cx: &kit::App,
    lifecycle: &RefCell<DesktopLifecycle>,
    shutdown: &Cell<Option<DesktopShutdown>>,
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
            finish_app_exit(reaper, || flush_logs());
        }
    }
}

fn finish_app_exit(reaper: DesktopShutdown, shutdown_logs: impl FnOnce()) {
    reaper.finish();
    shutdown_logs();
}

fn main_window_options(cx: &kit::App) -> WindowOptions {
    let bounds = Bounds::centered(None, size(px(WINDOW_WIDTH), px(WINDOW_HEIGHT)), cx);
    axlauncher_ui::shell_window_options(
        BRAND_NAME,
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
    startup_probe: Option<StartupProbe>,
) {
    let options = main_window_options(cx);
    cx.spawn(async move |cx| {
        let opened = cx.update(|cx| start_main_window(options, cx, startup));
        finish_main_window_opening(
            cx,
            opened.await,
            lifecycle,
            flush_logs,
            previous_window,
            startup_probe,
        );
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
    _startup_probe: Option<StartupProbe>,
) {
    let error = match opened {
        Ok(_) => {
            lifecycle
                .borrow_mut()
                .observe(Stage::Ready, StageStatus::Ready);
            if let Some(previous) = previous_window {
                close_previous_window(cx, previous);
            }
            #[cfg(feature = "startup-probe")]
            if let Some(probe) = _startup_probe {
                probe.complete(cx);
            }
            return;
        }
        Err(error) => error,
    };
    tracing::error!(%error, "failed to open the Axolotl window");
    let reaper = {
        let mut lifecycle = lifecycle.borrow_mut();
        lifecycle.observe(Stage::Ready, StageStatus::Failed);
        lifecycle.begin_shutdown()
    };
    if let Some(reaper) = reaper {
        finish_app_exit(reaper, || flush_logs());
    }
    cx.update(|cx| cx.quit());
}

fn close_previous_window(cx: &mut kit::AsyncApp, previous: kit::AnyWindowHandle) {
    if let Err(error) = previous.update(cx, |_, window, _| window.remove_window()) {
        tracing::warn!(%error, "could not close the previous window after opening the main window");
    }
}

pub(crate) fn accent_for(preferences: AccentPreferences) -> axlauncher_ui::Accent {
    axlauncher_ui::Accent {
        rgb: preferences.rgb,
        atmosphere: preferences.atmosphere,
    }
}

pub(crate) fn palette_for(theme: ThemeChoice, appearance: kit::WindowAppearance) -> Palette {
    match theme {
        ThemeChoice::Dark => Palette::Dark,
        ThemeChoice::Light => Palette::Light,
        ThemeChoice::System => match appearance {
            kit::WindowAppearance::Light | kit::WindowAppearance::VibrantLight => Palette::Light,
            kit::WindowAppearance::Dark | kit::WindowAppearance::VibrantDark => Palette::Dark,
        },
    }
}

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
