// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::num::{NonZeroU16, NonZeroU32, NonZeroU64};
use std::path::PathBuf;
use std::time::Duration;
use uuid::Uuid;

use axlauncher_domain::memory::MemoryAllocation;
use axlauncher_event::{
    CallbackOptions, EventCategory, EventEnvelope, EventPayload, LifecyclePhase,
};
use axlauncher_scheduler_backend::{
    Cancellation, Command, CommandContext, Handler, HandlerOutcome, Reply, SchedulerError,
};
use axlauncher_state::SettingsChange;

use super::super::instance_settings::EditError;
use super::roots::RootChange;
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
    HeapEdit(EditError),
}

impl std::fmt::Display for SettingsCommandError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Scheduler(error) => write!(formatter, "The settings change failed: {error}"),
            Self::Settings(error) => error.fmt(formatter),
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
    Accent(super::AccentPreferences),
    Navigation(NavigationPreferences),
    MotionPreference(MotionPreference),
    LauncherLanguage(LauncherLanguage),
    DownloadLimits {
        connections: NonZeroU32,
        bytes_per_second: Option<NonZeroU64>,
    },
    DownloadSource(DownloadSource, SourcePreference),
    FallenProxy(bool),
    Doh(bool),
    GlobalHeap(MemoryAllocation),
}

#[derive(Debug, Clone)]
pub enum SettingsRequest {
    Home(super::HomeEdit),
    InstanceFavorite(String, bool),
    Workspace(Option<PathBuf>),
    CancelWorkspaceChange,
    AddMinecraftRoot(PathBuf),
    ImportMinecraftInstances(super::LauncherFolders),
    RemoveMinecraftRoot(Uuid),
    Theme(ThemeChoice),
    Accent(super::AccentEdit),
    Navigation(super::NavigationEdit),
    MotionPreference(MotionPreference),
    LauncherLanguage(LauncherLanguage),
    DownloadLimits(DownloadLimitEdit),
    DownloadSource(DownloadSource, SourcePreference),
    FallenProxy(bool),
    Doh(bool),
}

#[derive(Debug, Clone, Copy, Default)]
pub struct DownloadLimitEdit {
    pub connections: Option<NonZeroU32>,
    pub bytes_per_second: Option<u64>,
}

impl SettingsRequest {
    // no-trace: Compares an explicit selection with cached settings without dispatch or I/O.
    pub fn would_change_preferences(&self, saved: &SettingsSnapshot) -> bool {
        match prepare(self) {
            Ok(PreparedSettings {
                mutation: SettingsMutation::Changes(changes),
                ..
            }) => saved.would_change(changes),
            _ => false,
        }
    }
}

pub type SettingsReply =
    Reply<Option<super::super::events::EventView<SettingsCommitted>>, SettingsCommandError>;

#[derive(Debug, Clone)]
pub struct PreparedSettings {
    pub(super) view: PreparedView,
    pub(super) mutation: SettingsMutation,
}

#[derive(Debug, Clone)]
pub(super) enum PreparedView {
    Fixed(SettingsChangeView),
    Accent,
    Navigation,
    DownloadLimits,
}

impl PreparedView {
    pub(super) fn committed(self, data: &axlauncher_state::SettingsData) -> SettingsChangeView {
        match self {
            Self::Fixed(view) => view,
            Self::Accent => SettingsChangeView::Accent(data.accent()),
            Self::Navigation => SettingsChangeView::Navigation(data.navigation()),
            Self::DownloadLimits => {
                let (connections, bytes_per_second) = data.download_limits();
                SettingsChangeView::DownloadLimits {
                    connections,
                    bytes_per_second,
                }
            }
        }
    }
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
        view: PreparedView::Fixed(SettingsChangeView::GlobalHeap(memory)),
        mutation: SettingsMutation::Heap { expected, memory },
    })
}

macro_rules! pref {
    ($variant:ident, $value:ident) => {
        Ok(single(
            SettingsChangeView::$variant(*$value),
            SettingsChange::$variant(*$value),
        ))
    };
}

fn prepare(request: &SettingsRequest) -> Result<PreparedSettings, SettingsCommandError> {
    match request {
        SettingsRequest::Workspace(path) => Ok(root(RootChange::Workspace(path.clone()))),
        SettingsRequest::CancelWorkspaceChange => Ok(root(RootChange::CancelWorkspace)),
        SettingsRequest::AddMinecraftRoot(path) => Ok(root(RootChange::Add(path.clone()))),
        SettingsRequest::ImportMinecraftInstances(folders) => {
            Ok(root(RootChange::Import(folders.clone())))
        }
        SettingsRequest::RemoveMinecraftRoot(id) => Ok(root(RootChange::Remove(*id))),
        SettingsRequest::Home(value) => Ok(single(
            SettingsChangeView::Home,
            SettingsChange::Home(value.clone()),
        )),
        SettingsRequest::InstanceFavorite(key, enabled) => Ok(single(
            SettingsChangeView::InstanceFavorites,
            SettingsChange::InstanceFavorite(key.clone(), *enabled),
        )),
        SettingsRequest::Theme(theme) => pref!(Theme, theme),
        SettingsRequest::Accent(edit) => {
            Ok(single(PreparedView::Accent, SettingsChange::Accent(*edit)))
        }
        SettingsRequest::Navigation(edit) => Ok(single(
            PreparedView::Navigation,
            SettingsChange::Navigation(*edit),
        )),
        SettingsRequest::MotionPreference(preference) => pref!(MotionPreference, preference),
        SettingsRequest::LauncherLanguage(language) => pref!(LauncherLanguage, language),
        SettingsRequest::DownloadLimits(edit) => Ok(download_limits(*edit)),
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
    }
}

fn root(change: RootChange) -> PreparedSettings {
    let view = match change {
        RootChange::Workspace(_) | RootChange::CancelWorkspace => SettingsChangeView::Workspace,
        RootChange::Add(_) | RootChange::Import(_) | RootChange::Remove(_) => {
            SettingsChangeView::MinecraftRoots
        }
    };
    PreparedSettings {
        view: PreparedView::Fixed(view),
        mutation: SettingsMutation::Roots(change),
    }
}

fn download_limits(edit: DownloadLimitEdit) -> PreparedSettings {
    let mut changes = Vec::new();
    if let Some(count) = edit.connections {
        changes.push(SettingsChange::DownloadConnections(count));
    }
    if let Some(speed) = edit.bytes_per_second {
        changes.push(SettingsChange::DownloadSpeedLimit(NonZeroU64::new(speed)));
    }
    PreparedSettings {
        view: PreparedView::DownloadLimits,
        mutation: SettingsMutation::Changes(changes),
    }
}

impl From<SettingsChangeView> for PreparedView {
    fn from(view: SettingsChangeView) -> Self {
        Self::Fixed(view)
    }
}

fn single(view: impl Into<PreparedView>, change: SettingsChange) -> PreparedSettings {
    PreparedSettings {
        view: view.into(),
        mutation: SettingsMutation::Changes(vec![change]),
    }
}
