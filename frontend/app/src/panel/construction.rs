// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::environment::RootInit;
use super::*;
use crate::Startup;
use crate::discover::DiscoverEvent;

#[cfg(feature = "dev-tools")]
pub(super) struct DebugTools {
    pub(super) download_debug: Entity<download_debug::DownloadDebug>,
    pub(super) ai_server_debug: Entity<ai_server_debug::AiServerDebug>,
    pub(super) content_debug: Entity<content_debug::ContentDebug>,
    pub(super) component_preview: Entity<component_preview::ComponentPreview>,
    pub(super) inspection: instances::launch::Inspection,
}

#[cfg(feature = "dev-tools")]
impl DebugTools {
    fn new(
        download_debug: Entity<download_debug::DownloadDebug>,
        ai_server_debug: Entity<ai_server_debug::AiServerDebug>,
        window: &mut Window,
        cx: &mut Context<'_, RootView>,
    ) -> Self {
        Self {
            download_debug,
            ai_server_debug,
            content_debug: cx.new(|cx| content_debug::ContentDebug::new(window, cx)),
            component_preview: cx.new(|cx| component_preview::ComponentPreview::new(window, cx)),
            inspection: instances::launch::Inspection::default(),
        }
    }
}

impl RootView {
    fn navigation_preferences(loaded: &crate::Loaded) -> NavigationPreferences {
        loaded
            .settings
            .as_ref()
            .map(|settings| settings.navigation())
            .unwrap_or_default()
    }

    fn install_mode(
        loaded: &crate::Loaded,
        mode: axlauncher_mode::ModeSource,
        cx: &mut Context<'_, Self>,
    ) -> axlauncher_mode::MotionPreference {
        let preference = loaded
            .settings
            .as_ref()
            .map(|settings| settings.motion_preference())
            .unwrap_or_default();
        axlauncher_ui::mode::install_mode_runtime(cx, mode, preference);
        preference
    }

    pub(crate) fn new(startup: Startup, window: &mut Window, cx: &mut Context<'_, Self>) -> Self {
        let (theme, accent) = startup.apply_palette(window, cx);
        let Startup {
            loaded,
            instances,
            events,
            settings,
            modpacks,
            content,
            mode,
        } = startup;
        let motion_preference = Self::install_mode(&loaded, mode, cx);
        let events = events.for_window();
        cx.set_global(super::instances::crash_dialog::LogShareRuntime(
            events.runtime(),
        ));
        let ui = ui_scheduler(cx);
        let workspace_input = Self::new_workspace_input(loaded.settings.as_ref(), window, cx);
        let profile_creation = Self::new_profile_creation(&loaded, events.clone(), window, cx);
        let modpack_attempts = cx.new(|_| ModpackAttempts::new(modpacks.clone()));
        let download_sources = Self::new_download_sources(loaded.settings.as_ref(), window, cx);
        let accounts = Self::new_accounts(&loaded, events.clone(), window, cx);
        let java = Self::new_java_panel(loaded.paths.clone(), events.clone(), cx);
        #[cfg(feature = "dev-tools")]
        let download_debug = Self::new_download_debug(&loaded, &events, window, cx);
        #[cfg(feature = "dev-tools")]
        let ai_server_debug = Self::new_ai_server_debug(&loaded, &events, window, cx);
        let content_index = Self::new_content_index(events.clone(), content.clone(), window, cx);
        let mut view = Self::assemble(
            RootInit {
                accent,
                loaded,
                instances,
                events,
                ui,
                settings_client: settings,
                workspace_input,
                profile_creation,
                theme,
                motion_preference,
                modpacks,
                modpack_attempts,
                download_sources,
                accounts,
                java,
                #[cfg(feature = "dev-tools")]
                download_debug,
                #[cfg(feature = "dev-tools")]
                ai_server_debug,
                content_index,
                content_client: content,
            },
            window,
            cx,
        );
        Self::finish_new(&mut view, window, cx);
        view
    }

    fn finish_new(view: &mut Self, window: &mut Window, cx: &mut Context<'_, Self>) {
        cx.observe_window_appearance(window, |view, window, cx| {
            view.system_appearance_changed(window.appearance(), cx)
        })
        .detach();
        view.configure_backdrop(window, cx);
        view.apply_navigation_layout(cx);
        view.initialize_events(window, cx);
        Self::bind_back_shortcut(window, cx);
        view.refresh_home(false, cx);
        view.sync_content_destinations(cx);
        view.observe_instance_window(window, cx);
        view.startup_schematic(window, cx);
        cx.observe(&view.lab, |root, _, cx| {
            root.refresh_trail(shell::Page::Lab, cx)
        })
        .detach();
    }

    fn initialize_events(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.bind_account_events(cx);
        (Self::SETTINGS_FEATURE.bind)(self, window, cx);
        self.rooms
            .update(cx, |rooms, cx| rooms.initialize(window, cx));
        self.bind_instance_events(cx);
        self.record_loaded_selection(None);
        self.record_data_root();
    }

    fn startup_schematic(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let Some(path) = std::env::args_os()
            .skip(1)
            .map(PathBuf::from)
            .find(|p| p.is_absolute() && axlauncher_lab::is_schematic(p))
        else {
            return;
        };
        self.show_schematic(path, window, cx);
    }
    fn assemble(init: RootInit, window: &mut Window, cx: &mut Context<'_, Self>) -> Self {
        let loaded = init.loaded;
        let downloads = Self::new_downloads(&init.events, window, cx);
        #[cfg(feature = "dev-tools")]
        let debug = DebugTools::new(init.download_debug, init.ai_server_debug, window, cx);
        Self {
            page: shell::Page::Home,
            home: home::HomeState::new(cx),
            navigation: shell::Navigation::default(),
            backdrop: axlauncher_ui::WindowBackgroundAppearance::Opaque,
            settings_search: Self::new_settings_search(window, cx),
            lab: cx.new(|cx| axlauncher_lab::LabHome::new(window, cx)),
            navigation_preferences: Self::navigation_preferences(&loaded),
            creating: Self::new_creating(&init.events, cx),
            download_indicator: Self::new_download_indicator(&downloads, cx),
            downloads,
            discover: Self::new_discover(&loaded, &init.events, &init.modpack_attempts, window, cx),
            #[cfg(feature = "dev-tools")]
            debug,
            content_index: init.content_index,
            content_client: init.content_client,
            screenshots: Self::new_screenshots(&init.events, loaded.paths.as_ref(), window, cx),
            rooms: shell::rooms::RoomsPanel::create(&init.events, &init.accounts, window, cx),
            events: init.events,
            ui: init.ui,
            download_limits: Self::new_download_limits(&loaded, window, cx),
            paths: loaded.paths,
            notice: loaded.notice,
            pending_toasts: Vec::new(),
            library: Self::new_library(window, cx),
            settings: loaded.settings,
            settings_client: init.settings_client,
            last_settings_commit: None,
            theme: init.theme,
            accent: init.accent,
            recent_accents: Vec::new(),
            motion_preference: init.motion_preference,
            workspace_input: init.workspace_input,
            root_editing: false,
            accounts: init.accounts,
            profile_creation: init.profile_creation,
            instances: instances::InstancesState::new(init.instances),
            instance_operations: instances::InstanceOperations::default(),
            instance_subscriptions: instances::InstanceBindings::default(),
            java: init.java,
            modpacks: init.modpacks,
            modpack_attempts: init.modpack_attempts,
            exports: HashMap::new(),
            pack_checks: std::collections::HashMap::new(),
            download_sources: init.download_sources,
            memory_edits: memory_edits::MemoryEdits::default(),
            launches: HashMap::new(),
            crash_reports: HashMap::new(),
            appearance_saves: environment::settings_commands::AppearanceSaves::default(),
            environment_feedback: environment::EnvironmentFeedback::default(),
            language_picker: Self::new_language_picker(window, cx),
            activity: activity::ActivityLog::new(),
            account_events: PanelSubscriptions::default(),
            launch_controls: HashMap::new(),
            launch_watchers: HashMap::new(),
        }
    }

    fn discover_pack_event(
        &mut self,
        _: &Entity<Discover>,
        event: &DiscoverEvent,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        match event {
            DiscoverEvent::OpenModpackInstall(project) => {
                self.open_catalog_pack((**project).clone(), window, cx)
            }
            DiscoverEvent::UpgradeInstance(id) => {
                self.show_instance_content(*id, window, cx);
                self.check_pack_update(*id, window, cx);
            }
            DiscoverEvent::ReturnToInstanceContent(id) => {
                self.return_to_instance_content(*id, window, cx)
            }
            DiscoverEvent::ManageInstances => self.select_page(shell::Page::Instances, window, cx),
        }
    }

    fn new_discover(
        loaded: &Loaded,
        events: &DesktopEvents,
        attempts: &Entity<ModpackAttempts>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Entity<Discover> {
        let discover = cx.new(|cx| {
            let mut view = Discover::new(loaded.paths.clone(), events.clone(), window, cx);
            view.set_filter_options(
                SettingsSnapshot::download_options(loaded.settings.as_ref()),
                cx,
            );
            view
        });
        cx.observe(&discover, |root, _, cx| {
            root.refresh_trail(shell::Page::Discover, cx)
        })
        .detach();
        cx.subscribe_in(&discover, window, Self::discover_pack_event)
            .detach();
        cx.subscribe_in(attempts, window, Self::discover_attempt_event)
            .detach();
        discover
    }

    fn new_creating(events: &DesktopEvents, cx: &mut Context<'_, Self>) -> instances::Creating {
        let mut subscription = PanelSubscriptions::new(EventScope::Downloads);
        subscription.subscribe_latest(
            events,
            "creation-tasks",
            RootView::creation_tasks_changed,
            cx,
        );
        let (revision, tasks) = events.download_center().snapshot();
        instances::Creating::new(revision, tasks, subscription)
    }

    fn new_download_indicator(
        downloads: &Entity<downloads::DownloadsPanel>,
        cx: &mut Context<'_, Self>,
    ) -> Entity<downloads::DownloadIndicator> {
        let panel = downloads.clone();
        cx.new(|cx| downloads::DownloadIndicator::new(panel, cx))
    }

    fn new_downloads(
        events: &DesktopEvents,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Entity<downloads::DownloadsPanel> {
        let root = cx.weak_entity();
        let instance: Box<downloads::artwork::InstanceArt> =
            Box::new(move |directory, pack, expanded, cx| {
                let root = root.upgrade()?;
                let view = root.read(cx);
                let entry = view.instances.find(directory)?;
                use axlauncher_ui::prelude::*;
                Some(downloads::artwork::InstanceHeader {
                    name: entry.name().to_owned(),
                    cover: expanded.then(|| view.download_cover(entry, cx)),
                    icon: pack.then(|| view.instance_icon(entry, false, cx).border_0()),
                    ready: expanded && view.instance_cover_ready(entry),
                })
            });
        let panel = cx.new(|cx| downloads::DownloadsPanel::new(events, instance, cx));
        cx.subscribe_in(&panel, window, Self::modpack_download_action)
            .detach();
        panel
    }

    fn new_accounts(
        loaded: &Loaded,
        events: DesktopEvents,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Entity<accounts::AccountsPanel> {
        let accounts = cx.new(|cx| {
            accounts::AccountsPanel::new(
                loaded.paths.as_ref(),
                loaded.settings.as_ref(),
                events,
                window,
                cx,
            )
        });
        cx.observe(&accounts, |_, _, cx| cx.notify()).detach();
        window
            .subscribe(&accounts, cx, accounts::show_dialog)
            .detach();
        cx.subscribe_in(&accounts, window, Self::open_account_center)
            .detach();
        accounts
    }

    fn new_profile_creation(
        loaded: &Loaded,
        events: DesktopEvents,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Entity<profile_creation::ProfileCreation> {
        let options = SettingsSnapshot::download_options(loaded.settings.as_ref());
        let form = cx.new(|cx| {
            profile_creation::ProfileCreation::new(
                loaded.paths.is_some(),
                options,
                events,
                window,
                cx,
            )
        });
        form.update(cx, |form, cx| {
            form.configure_roots(loaded.settings.as_ref(), window, cx)
        });
        cx.subscribe(&form, Self::create_profile).detach();
        cx.subscribe_in(&form, window, Self::browse_creation_directory)
            .detach();
        form
    }

    fn new_java_panel(
        paths: Option<DataRoot>,
        events: DesktopEvents,
        cx: &mut Context<'_, Self>,
    ) -> Entity<java::JavaPanel> {
        let panel = cx.new(|cx| java::JavaPanel::new(paths, events, cx));
        #[cfg(feature = "dev-tools")]
        cx.subscribe(&panel, Self::java_changed).detach();
        cx.observe(&panel, |_, _, cx| cx.notify()).detach();
        panel
    }
}
