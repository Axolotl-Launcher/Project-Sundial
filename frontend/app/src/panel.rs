// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::{collections::HashMap, num::NonZeroU64, path::Path, path::PathBuf};

use axlauncher_core::desktop::accounts::SignInProxy;
use axlauncher_core::desktop::bootstrap::DataRoot;
use axlauncher_core::desktop::content::ContentClient;
use axlauncher_core::desktop::events::{DesktopEvents, EventOrigin, EventScope, EventView};
use axlauncher_core::desktop::instance_model::{Instance, InstanceId, InstanceRoot};
use axlauncher_core::desktop::launching::{LaunchFailureKind, LaunchJob, LaunchOutcome, Player};
use axlauncher_core::desktop::modpacks::ModpackClient;
use axlauncher_core::desktop::settings::{
    AccentPreferences, MinecraftRoot, NavigationPreferences, SettingsClient, SettingsCommandError,
    SettingsCommitted, SettingsReply, SettingsSnapshot, ThemeChoice, fallen_proxy,
};
use axlauncher_scheduler::{FrontendScheduler, UiKey};
use axlauncher_ui::{AppContext, Context, Entity, InputState, NotificationType, Task, Window};

use crate::Loaded;
use crate::discover::Discover;
use crate::event_subscriptions::PanelSubscriptions;
use crate::launches::{self, Launch};
use crate::modpacks::attempts::ModpackAttempts;
use crate::ui_scheduler::{submit_window_reply, ui_scheduler};

pub(crate) mod accounts;
mod activity;
#[cfg(feature = "dev-tools")]
#[path = "dev_tools/ai_server_debug.rs"]
mod ai_server_debug;
#[cfg(feature = "dev-tools")]
mod component_preview;
mod connections;
mod construction;
#[cfg(feature = "dev-tools")]
#[path = "dev_tools/content_debug.rs"]
mod content_debug;
#[cfg(feature = "dev-tools")]
mod debug_state;
mod discover_modpacks;
#[cfg(feature = "dev-tools")]
#[path = "dev_tools/download_debug.rs"]
mod download_debug;
#[path = "panel/downloads/limits.rs"]
mod download_limits;
#[path = "panel/downloads/page.rs"]
mod downloads;
mod drop_import;
mod environment;
mod home;
mod instances;
mod java;
mod memory_edits;
mod profile_creation;
mod service_sources;
pub(crate) mod shell;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CreationOrigin {
    Home,
    Library,
}

pub(crate) struct RootView {
    page: shell::Page,
    home: home::HomeState,
    navigation: shell::Navigation,
    backdrop: axlauncher_ui::WindowBackgroundAppearance,
    events: DesktopEvents,
    ui: FrontendScheduler,
    paths: Option<DataRoot>,
    notice: Option<String>,
    pending_toasts: Vec<(NotificationType, String)>,
    library: instances::Library,
    screenshots: Entity<instances::Screenshots>,
    settings: Option<SettingsSnapshot>,
    settings_search: Entity<InputState>,
    settings_client: Option<SettingsClient>,
    last_settings_commit: Option<(EventScope, NonZeroU64)>,
    theme: ThemeChoice,
    accent: AccentPreferences,
    recent_accents: Vec<[u8; 3]>,
    navigation_preferences: NavigationPreferences,
    motion_preference: axlauncher_mode::MotionPreference,
    workspace_input: Entity<InputState>,
    root_editing: bool,
    accounts: Entity<accounts::AccountsPanel>,
    profile_creation: Entity<profile_creation::ProfileCreation>,
    instances: instances::InstancesState,
    instance_operations: instances::InstanceOperations,
    instance_subscriptions: instances::InstanceBindings,
    java: Entity<java::JavaPanel>,
    modpacks: ModpackClient,
    modpack_attempts: Entity<ModpackAttempts>,
    exports: HashMap<PathBuf, instances::ExportRun>,
    pack_checks: HashMap<InstanceId, discover_modpacks::CheckedPack>,
    downloads: Entity<downloads::DownloadsPanel>,
    download_indicator: Entity<downloads::DownloadIndicator>,
    lab: Entity<axlauncher_lab::LabHome>,
    #[cfg(feature = "dev-tools")]
    debug: construction::DebugTools,
    content_index: Entity<instances::ContentIndexDebug>,
    content_client: ContentClient,
    discover: Entity<Discover>,
    download_limits: download_limits::DownloadLimits,
    download_sources: service_sources::DownloadSources,
    memory_edits: memory_edits::MemoryEdits,
    launches: HashMap<PathBuf, instances::LaunchRecord>,
    appearance_saves: environment::settings_commands::AppearanceSaves,
    environment_feedback: environment::EnvironmentFeedback,
    language_picker: environment::LanguagePicker,
    activity: activity::ActivityLog,
    rooms: Entity<shell::rooms::RoomsPanel>,
    account_events: PanelSubscriptions,
    launch_controls: HashMap<PathBuf, axlauncher_core::desktop::launching::LaunchControl>,
    launch_watchers: HashMap<PathBuf, Task<()>>,
}

impl RootView {
    fn show_schematic(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.lab.update(cx, |lab, cx| {
            lab.open_schematic(path, self.paths.clone(), cx)
        });
        self.open_from_instance(shell::Page::Lab, window, cx);
    }

    fn start_launch(
        &mut self,
        directory: &Path,
        job: LaunchJob,
        player: Player,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.set_launch(directory, job.version_id(), Launch::Starting, None, cx);
        let options = SettingsSnapshot::download_options(self.settings.as_ref());
        let version = job.version_id().to_owned();
        let launch = match launches::start(
            job,
            directory.to_path_buf(),
            player,
            options,
            &self.events,
            cx,
        ) {
            Ok(launch) => launch,
            Err(error) => {
                let outcome = LaunchOutcome::Failed(LaunchFailureKind::Admission);
                self.set_launch(
                    directory,
                    &version,
                    Launch::Failed(error.to_string()),
                    Some(instances::crash_dialog::Attempt::new(None, outcome)),
                    cx,
                );
                self.show_crash_report(directory, window, cx);
                return;
            }
        };
        self.launch_controls
            .insert(directory.to_owned(), launch.control.clone());
        self.launch_watchers.retain(|_, task| !task.is_ready());
        let window = window.window_handle();
        let watcher =
            cx.spawn(async move |view, cx| Self::watch_launch(launch, view, window, cx).await);
        self.launch_watchers.insert(directory.to_owned(), watcher);
    }
    fn handle_row_action(
        &mut self,
        directory: &Path,
        action: instances::RowAction,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        match action {
            instances::RowAction::Stop => self.stop(directory, cx),
            instances::RowAction::Launch => self.launch(directory, window, cx),
        }
    }

    fn home_page_is_open(&self) -> bool {
        matches!(self.page, shell::Page::Home | shell::Page::Article)
    }

    fn show_new_instance(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let origin = if self.page == shell::Page::Home {
            CreationOrigin::Home
        } else {
            CreationOrigin::Library
        };
        self.navigate(shell::Page::NewInstance(origin), window, cx);
    }

    fn show_instances(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.select_page(shell::Page::Instances, window, cx);
    }

    fn instances_page_is_open(&self) -> bool {
        self.page == shell::Page::Instances
    }

    fn content_instance(&self) -> Option<InstanceId> {
        match self.page {
            shell::Page::InstanceContent(id) => Some(id),
            _ => None,
        }
    }

    #[cfg(feature = "dev-tools")]
    fn invalidate_inspection(&mut self) {
        self.debug.inspection = instances::launch::Inspection::default();
    }

    fn show_creation(
        &mut self,
        name: &str,
        result: Result<PathBuf, String>,
        cx: &mut Context<'_, Self>,
    ) {
        match result {
            Ok(directory) => {
                self.show_operation_success(format!("Created {name} at {}", directory.display()))
            }
            Err(error) => self.show_operation_error(error),
        }
        cx.notify();
    }

    fn directory_snapshot_changed(&mut self, old: Option<InstanceId>, cx: &mut Context<'_, Self>) {
        if self.page == shell::Page::Screenshots {
            self.refresh_screenshots(cx);
        }
        self.invalidate_artwork(cx);
        self.record_loaded_selection(old);
        #[cfg(feature = "dev-tools")]
        self.invalidate_inspection();
        self.defer_content_index(cx);
        self.sync_content_destinations(cx);
        self.instance_selection_changed(cx);
    }

    fn instance_selection_changed(&mut self, cx: &mut Context<'_, Self>) {
        self.refresh_home(false, cx);
        cx.notify();
    }

    fn instance_deleted(
        &mut self,
        id: InstanceId,
        directory: &Path,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.launches.remove(directory);
        self.leave_deleted_instance(id, window, cx);
    }

    fn record_loaded_selection(&mut self, previous: Option<InstanceId>) {
        if let Err(error) = self.publish_instance_selection(previous, EventOrigin::System) {
            self.show_operation_error(error.to_string());
        }
    }

    fn registered_pack_roots(&self) -> Vec<MinecraftRoot> {
        self.settings
            .as_ref()
            .map(|settings| settings.minecraft_roots().cloned().collect::<Vec<_>>())
            .unwrap_or_default()
    }

    pub(super) fn pack_destinations(
        &self,
    ) -> (
        Vec<MinecraftRoot>,
        crate::modpacks::install_folder::TakenFolders,
    ) {
        let roots = self.registered_pack_roots();
        let folders = std::iter::once(InstanceRoot::Workspace)
            .chain(roots.iter().cloned().map(InstanceRoot::Minecraft))
            .map(|root| {
                let folders = self
                    .instances
                    .entries()
                    .filter(|entry| entry.location().belongs_to(&root))
                    .filter_map(discover_modpacks::folder_name)
                    .collect::<std::collections::BTreeSet<_>>();
                (root, folders)
            })
            .collect();
        (roots, folders)
    }

    pub(in crate::panel) fn prune_pack_checks(&mut self) {
        let instances = &self.instances;
        self.pack_checks.retain(|id, checked| {
            instances
                .entries()
                .any(|entry| entry.id() == *id && entry.pack_link() == Some(&checked.link))
        });
    }

    fn sync_modpack_context(&mut self, cx: &mut Context<'_, Self>) {
        self.prune_pack_checks();
        let linked = self
            .instances
            .entries()
            .filter_map(discover_modpacks::linked_pack)
            .collect();
        self.discover
            .update(cx, |view, cx| view.set_linked_packs(linked, cx));
    }

    fn content_instance_entry(&self, id: InstanceId) -> Option<&Instance> {
        self.instances
            .entries()
            .find(|instance| instance.id() == id)
    }

    fn show_instance_content(
        &mut self,
        id: InstanceId,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.navigate(shell::Page::InstanceContent(id), window, cx);
    }

    fn show_workflow(
        &mut self,
        editor: instances::Workflow,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.enter_workflow(editor, window, cx);
    }

    fn show_operation_error(&mut self, message: impl Into<String>) {
        let message = message.into();
        #[cfg(feature = "dev-tools")]
        self.activity.error(message.clone());
        self.pending_toasts.push((NotificationType::Error, message));
    }

    fn show_operation_success(&mut self, message: String) {
        #[cfg(feature = "dev-tools")]
        self.activity.success(message.clone());
        self.pending_toasts
            .push((NotificationType::Success, message));
    }

    fn settings_readonly(&self) -> bool {
        self.paths.is_none()
            || self
                .settings
                .as_ref()
                .is_none_or(SettingsSnapshot::is_read_only)
    }

    fn apply_settings_reply(
        &mut self,
        commit: Option<&EventView<SettingsCommitted>>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        (Self::SETTINGS_FEATURE.apply_commit)(self, commit, window, cx);
    }

    fn submit_settings(
        &self,
        key: UiKey,
        reply: SettingsReply,
        apply: impl FnOnce(
            &mut Self,
            Result<(), SettingsCommandError>,
            &mut Window,
            &mut Context<'_, Self>,
        ) + 'static,
        window: &Window,
        cx: &mut Context<'_, Self>,
    ) {
        submit_window_reply(
            &self.ui,
            key,
            reply,
            move |view, result, window, cx| {
                let feedback =
                    result.map(|commit| view.apply_settings_reply(commit.as_ref(), window, cx));
                apply(view, feedback, window, cx);
            },
            window,
            cx,
        );
    }

    fn fallen_proxy(&self) -> Option<SignInProxy> {
        fallen_proxy(self.settings.as_ref())
    }
}
