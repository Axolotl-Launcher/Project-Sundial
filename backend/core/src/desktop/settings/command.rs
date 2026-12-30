// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::num::{NonZeroU16, NonZeroU32, NonZeroU64};
use std::path::PathBuf;
use std::time::Duration;
use uuid::Uuid;

use axlauncher_domain::memory::MemoryAllocation;
use axlauncher_domain::normalize_game_language;
use axlauncher_event::{
    CallbackOptions, EventCategory, EventEnvelope, EventPayload, LifecyclePhase,
};
use axlauncher_scheduler_backend::{
    Cancellation, Command, CommandContext, Handler, HandlerOutcome, Reply, SchedulerError,
};
use axlauncher_state::SettingsChange;

use super::super::instance_settings::EditError;
use super::{
    DownloadSource, GlobalHeap, LauncherLanguage, MotionPreference, NavigationPreferences,
    SettingsSnapshot, SourcePreference, ThemeChoice,
};

const SETTINGS_HANDLER_TIMEOUT: std::time::Duration = Duration::from_secs(5);

#[derive(Debug, Clone)]
pub struct SettingsCommitted {
    pub(super) change: SettingsChangeView,
    pub(super) snapshot: SettingsSnapshot,
    pub(super) paths: super::super::data::DataRoot,
}

impl SettingsCommitted {
    pub fn change(&self) -> &SettingsChangeView {
        &self.change
    }

    pub fn paths(&self) -> &super::super::data::DataRoot {
        &self.paths
    }

    pub fn snapshot(&self) -> &SettingsSnapshot {
        &self.snapshot
    }
}

impl EventPayload for SettingsCommitted {
    const PROCESSORS: axlauncher_event::EventProcessors<Self> =
        axlauncher_event::EventProcessors::OBSERVE_ONLY;
    const CATEGORY: EventCategory = EventCategory::System;
    const PHASE: LifecyclePhase = LifecyclePhase::Observed;
    const SCHEMA_VERSION: NonZeroU16 = crate::desktop::EVENT_SCHEMA_VERSION;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsOutcome {
    Committed,
    Unchanged,
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SettingsRequestSettled {
    pub(super) outcome: SettingsOutcome,
}

impl SettingsRequestSettled {
    pub const fn outcome(self) -> SettingsOutcome {
        self.outcome
    }
}

impl EventPayload for SettingsRequestSettled {
    const PROCESSORS: axlauncher_event::EventProcessors<Self> =
        axlauncher_event::EventProcessors::OBSERVE_ONLY;
    const CATEGORY: EventCategory = EventCategory::System;
    const PHASE: LifecyclePhase = LifecyclePhase::Completed;
    const SCHEMA_VERSION: NonZeroU16 = crate::desktop::EVENT_SCHEMA_VERSION;
}

#[derive(Debug)]
pub enum SettingsCommandError {
    Scheduler(SchedulerError),
    Settings(axlauncher_state::SettingsError),
    InvalidGameLanguage,
    HeapEdit(EditError),
}

impl std::fmt::Display for SettingsCommandError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Scheduler(error) => write!(formatter, "The settings change failed: {error}"),
            Self::Settings(error) => error.fmt(formatter),
            Self::InvalidGameLanguage => {
                formatter.write_str("The game language is not a valid locale code.")
            }
            Self::HeapEdit(error) => error.fmt(formatter),
        }
    }
}

impl std::error::Error for SettingsCommandError {}

impl From<SchedulerError> for SettingsCommandError {
    fn from(error: SchedulerError) -> Self {
        Self::Scheduler(error)
    }
}

impl From<axlauncher_state::SettingsError> for SettingsCommandError {
    fn from(error: axlauncher_state::SettingsError) -> Self {
        Self::Settings(error)
    }
}

#[derive(Debug, Clone)]
pub enum SettingsChangeView {
    Home,
    InstanceFavorites,
    Workspace,
    MinecraftRoots,
    Theme(ThemeChoice),
    MotionPreference(MotionPreference),
    LauncherLanguage(LauncherLanguage),
    DefaultGameLanguage(String),
    DownloadLimits {
        connections: NonZeroU32,
        bytes_per_second: Option<NonZeroU64>,
    },
    DownloadSource(DownloadSource, SourcePreference),
    FallenProxy(bool),
    Doh(bool),
    GlobalHeap(MemoryAllocation),
    Environment {
        theme: Option<ThemeChoice>,
        navigation: Option<NavigationPreferences>,
        motion_preference: Option<MotionPreference>,
        default_game_language: Option<String>,
    },
}

#[derive(Debug, Clone)]
pub enum SettingsRequest {
    Home(super::HomePreferences),
    InstanceFavorite(String, bool),
    Workspace(Option<PathBuf>),
    CancelWorkspaceChange,
    AddMinecraftRoot(PathBuf),
    RemoveMinecraftRoot(Uuid),
    Theme(ThemeChoice),
    MotionPreference(MotionPreference),
    LauncherLanguage(LauncherLanguage),
    DefaultGameLanguage(String),
    DownloadLimits {
        connections: NonZeroU32,
        bytes_per_second: Option<NonZeroU64>,
    },
    DownloadSource(DownloadSource, SourcePreference),
    FallenProxy(bool),
    Doh(bool),
    Environment {
        theme: Option<ThemeChoice>,
        navigation: Option<NavigationPreferences>,
        motion_preference: Option<MotionPreference>,
        default_game_language: Option<String>,
    },
}

pub type SettingsReply =
    Reply<Option<super::super::events::EventView<SettingsCommitted>>, SettingsCommandError>;

#[derive(Debug, Clone)]
pub struct PreparedSettings {
    pub(super) view: SettingsChangeView,
    pub(super) mutation: SettingsMutation,
}

#[derive(Debug, Clone)]
pub(super) enum SettingsMutation {
    Changes(Vec<SettingsChange>),
    Roots(super::roots::RootChange),
    Heap {
        expected: MemoryAllocation,
        memory: MemoryAllocation,
    },
}

#[derive(Debug, Clone)]
pub(super) enum SettingsEdit {
    Preferences(SettingsRequest),
    GlobalHeap {
        expected: MemoryAllocation,
        choice: GlobalHeap,
    },
}

#[derive(Debug, Clone)]
pub struct SettingsCommand(pub(super) SettingsEdit);

impl EventPayload for SettingsCommand {
    const PROCESSORS: axlauncher_event::EventProcessors<Self> =
        axlauncher_event::EventProcessors::OBSERVE_ONLY;
    const CATEGORY: EventCategory = EventCategory::System;
    const PHASE: LifecyclePhase = LifecyclePhase::Requested;
    const SCHEMA_VERSION: NonZeroU16 = crate::desktop::EVENT_SCHEMA_VERSION;
}

impl Command for SettingsCommand {
    type Progress = ();
    type Prepared = PreparedSettings;
    type Output = Option<super::super::events::EventView<SettingsCommitted>>;
    type Error = SettingsCommandError;
}

pub(super) struct SettingsHandler;

pub(super) const SETTINGS_HANDLER: CallbackOptions =
    CallbackOptions::new("settings", 0, SETTINGS_HANDLER_TIMEOUT);

fn prepare_edit(
    edit: &SettingsEdit,
    cancellation: &Cancellation,
) -> Result<PreparedSettings, SettingsCommandError> {
    if cancellation.is_cancelled() {
        return Err(SchedulerError::Cancelled.into());
    }
    match edit {
        SettingsEdit::Preferences(request) => prepare(request),
        SettingsEdit::GlobalHeap { expected, choice } => prepare_heap(*expected, *choice),
    }
}

impl Handler<SettingsCommand> for SettingsHandler {
    fn handle<'work>(
        &'work self,
        command: &'work EventEnvelope<SettingsCommand>,
        context: CommandContext<()>,
        prepared: &'work mut Option<PreparedSettings>,
    ) -> futures::future::BoxFuture<'work, Result<HandlerOutcome, SettingsCommandError>> {
        let trace = super::super::events::event_trace(*command.metadata()).child();
        Box::pin(axlauncher_observability::instrument_result(
            "settings.prepare",
            trace,
            async move {
                *prepared = Some(prepare_edit(&command.payload().0, context.cancellation())?);
                Ok(HandlerOutcome::Continue)
            },
        ))
    }
}

fn prepare_heap(
    expected: MemoryAllocation,
    choice: GlobalHeap,
) -> Result<PreparedSettings, SettingsCommandError> {
    let memory = choice.validate().map_err(SettingsCommandError::HeapEdit)?;
    Ok(PreparedSettings {
        view: SettingsChangeView::GlobalHeap(memory),
        mutation: SettingsMutation::Heap { expected, memory },
    })
}

fn prepare(request: &SettingsRequest) -> Result<PreparedSettings, SettingsCommandError> {
    use super::roots::RootChange;
    match request {
        SettingsRequest::Workspace(path) => Ok(root(
            SettingsChangeView::Workspace,
            RootChange::Workspace(path.clone()),
        )),
        SettingsRequest::CancelWorkspaceChange => Ok(root(
            SettingsChangeView::Workspace,
            RootChange::CancelWorkspace,
        )),
        SettingsRequest::AddMinecraftRoot(path) => Ok(root(
            SettingsChangeView::MinecraftRoots,
            RootChange::Add(path.clone()),
        )),
        SettingsRequest::RemoveMinecraftRoot(id) => Ok(root(
            SettingsChangeView::MinecraftRoots,
            RootChange::Remove(*id),
        )),
        SettingsRequest::Home(value) => Ok(single(
            SettingsChangeView::Home,
            SettingsChange::Home(value.clone()),
        )),
        SettingsRequest::InstanceFavorite(key, enabled) => Ok(single(
            SettingsChangeView::InstanceFavorites,
            SettingsChange::InstanceFavorite(key.clone(), *enabled),
        )),
        SettingsRequest::Theme(theme) => Ok(single(
            SettingsChangeView::Theme(*theme),
            SettingsChange::Theme(*theme),
        )),
        SettingsRequest::MotionPreference(preference) => Ok(single(
            SettingsChangeView::MotionPreference(*preference),
            SettingsChange::MotionPreference(*preference),
        )),
        SettingsRequest::LauncherLanguage(language) => Ok(single(
            SettingsChangeView::LauncherLanguage(*language),
            SettingsChange::LauncherLanguage(*language),
        )),
        SettingsRequest::DefaultGameLanguage(raw) => game_language(raw),
        SettingsRequest::DownloadLimits {
            connections,
            bytes_per_second,
        } => Ok(download_limits(*connections, *bytes_per_second)),
        SettingsRequest::DownloadSource(source, preference) => Ok(single(
            SettingsChangeView::DownloadSource(*source, *preference),
            SettingsChange::DownloadSource(*source, *preference),
        )),
        SettingsRequest::FallenProxy(enabled) => Ok(single(
            SettingsChangeView::FallenProxy(*enabled),
            SettingsChange::FallenProxy(*enabled),
        )),
        SettingsRequest::Doh(enabled) => Ok(single(
            SettingsChangeView::Doh(*enabled),
            SettingsChange::Doh(*enabled),
        )),
        SettingsRequest::Environment {
            theme,
            navigation,
            motion_preference,
            default_game_language,
        } => environment(
            *theme,
            *navigation,
            *motion_preference,
            default_game_language.as_deref(),
        ),
}

fn root(view: SettingsChangeView, change: super::roots::RootChange) -> PreparedSettings {
    PreparedSettings {
        view,
        mutation: SettingsMutation::Roots(change),
    }
}

fn download_limits(
    connections: NonZeroU32,
    bytes_per_second: Option<NonZeroU64>,
) -> PreparedSettings {
    PreparedSettings {
        view: SettingsChangeView::DownloadLimits {
            connections,
            bytes_per_second,
        },
        mutation: SettingsMutation::Changes(vec![
            SettingsChange::DownloadConnections(connections),
            SettingsChange::DownloadSpeedLimit(bytes_per_second),
        ]),
    }
}

fn single(view: SettingsChangeView, change: SettingsChange) -> PreparedSettings {
    PreparedSettings {
        view,
        mutation: SettingsMutation::Changes(vec![change]),
    }
}

fn environment(
    theme: Option<ThemeChoice>,
    navigation: Option<NavigationPreferences>,
    motion_preference: Option<MotionPreference>,
    default_game_language: Option<&str>,
) -> Result<PreparedSettings, SettingsCommandError> {
    let language = default_game_language
        .map(|raw| normalize_game_language(raw).ok_or(SettingsCommandError::InvalidGameLanguage))
        .transpose()?;
    let mut changes = Vec::with_capacity(4);
    if let Some(theme) = theme {
        changes.push(SettingsChange::Theme(theme));
    }
    if let Some(navigation) = navigation {
        changes.push(SettingsChange::Navigation(navigation));
    }
    if let Some(preference) = motion_preference {
        changes.push(SettingsChange::MotionPreference(preference));
    }
    if let Some(language) = &language {
        changes.push(SettingsChange::DefaultGameLanguage(language.clone()));
    }
    Ok(PreparedSettings {
        view: SettingsChangeView::Environment {
            theme,
            navigation,
            motion_preference,
            default_game_language: language,
        },
        mutation: SettingsMutation::Changes(changes),
    })
}

fn game_language(raw: &str) -> Result<PreparedSettings, SettingsCommandError> {
    let language = normalize_game_language(raw).ok_or(SettingsCommandError::InvalidGameLanguage)?;
    Ok(single(
        SettingsChangeView::DefaultGameLanguage(language.clone()),
        SettingsChange::DefaultGameLanguage(language),
    ))
}
