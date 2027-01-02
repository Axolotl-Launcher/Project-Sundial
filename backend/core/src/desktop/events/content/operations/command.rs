// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::{num::NonZeroU16, sync::Arc, time::Duration};

use axlauncher_event::{
    CallbackOptions, EventCategory, EventEnvelope, EventPayload, LifecyclePhase,
};
use axlauncher_scheduler_backend::{Command, CommandContext, Handler, HandlerOutcome};
use axlauncher_storage::DataDir;
use futures::{channel::oneshot, future::BoxFuture};

use crate::desktop::downloads::{DownloadCenter, DownloadTaskKind};

use super::super::{
    ContentInstance, ContentOperationKind, ContentRemoval, ContentSelection, ContentTasks,
    OperationError, RemovalReport, SetEnabledOutcome, SwitchOutcome, SwitchReport, UpgradeReport,
    VersionRef, adapters::on_remote, replacement::StagedReplacement, runtime,
};
use super::{
    download_task::PendingDownload,
    install::{ContentInstallReport, StagedInstall, prepare_install},
    local::{self, LocalInstall, LocalReport, StagedLocal},
    plan::ContentPlan,
    switch::stage_switch,
    upgrade::{self, StagedItem},
};

#[path = "submit.rs"]
mod submit;
pub use submit::ContentOperation;

const CONTENT_HANDLER_TIMEOUT: std::time::Duration = Duration::from_hours(24);

#[derive(Debug, PartialEq, Eq)]
pub struct ContentOutput<R> {
    pub report: R,
    pub revision: u64,
}

pub(super) const CONTENT_HANDLER: CallbackOptions =
    CallbackOptions::new("content-mutation", 0, CONTENT_HANDLER_TIMEOUT);

pub(super) enum ContentRequest {
    Local(Vec<LocalInstall>),
    Install(ContentPlan, std::sync::Mutex<Option<oneshot::Sender<()>>>),
    Remove(Vec<ContentSelection>, ContentRemoval),
    SetEnabled(ContentSelection, bool),
    Switch(ContentSelection, VersionRef),
    Upgrade(Vec<ContentSelection>),
}

impl ContentRequest {
    fn artwork(
        &self,
        instance: &ContentInstance,
        entries: &[axlauncher_instance_content::ContentEntry],
    ) -> crate::desktop::downloads::TaskArtwork {
        use crate::desktop::downloads::{TASK_ICON_LIMIT, TaskArtwork};
        let mut artwork = TaskArtwork {
            instance: Some(instance.directory().to_owned()),
            ..TaskArtwork::default()
        };
        let selected = match self {
            Self::Switch(item, _) => std::slice::from_ref(item),
            Self::Upgrade(items) => items.as_slice(),
            _ => return artwork,
        };
        artwork.set_names(selected.iter().map(|item| {
            entries
                .iter()
                .find(|entry| entry.relative_path == item.relative_path)
                .and_then(|entry| entry.catalog_details().project_name)
                .map(str::trim)
                .filter(|name| !name.is_empty())
                .unwrap_or_else(|| item.relative_path.rsplit('/').next().unwrap_or_default())
        }));
        artwork.local_icons = selected
            .iter()
            .filter_map(|item| {
                entries
                    .iter()
                    .find(|entry| entry.relative_path == item.relative_path)?
                    .icon
                    .clone()
            })
            .take(TASK_ICON_LIMIT)
            .collect();
        artwork
    }

    fn report_task_created(&self) -> Result<(), OperationError> {
        let Self::Install(_, sender) = self else {
            return Ok(());
        };
        let sender = sender.lock().map_err(|_| OperationError::Runtime)?.take();
        if let Some(sender) = sender
            && sender.send(()).is_err()
        {
            tracing::debug!("install task admission receiver closed");
        }
        Ok(())
    }

    pub(super) fn kind(&self) -> ContentOperationKind {
        match self {
            Self::Local(..) | Self::Install(..) => ContentOperationKind::Install,
            Self::Remove(..) => ContentOperationKind::Remove,
            Self::SetEnabled(..) => ContentOperationKind::SetEnabled,
            Self::Switch(..) => ContentOperationKind::Switch,
            Self::Upgrade(..) => ContentOperationKind::Upgrade,
        }
    }
}

pub(in crate::desktop::events::content) struct ContentCommand {
    pub(super) data: DataDir,
    pub(super) instance: ContentInstance,
    pub(super) request: ContentRequest,
}

impl EventPayload for ContentCommand {
    const PROCESSORS: axlauncher_event::EventProcessors<Self> =
        axlauncher_event::EventProcessors::OBSERVE_ONLY;
    const CATEGORY: EventCategory = EventCategory::Instance;
    const PHASE: LifecyclePhase = LifecyclePhase::Requested;
    const SCHEMA_VERSION: NonZeroU16 = crate::desktop::EVENT_SCHEMA_VERSION;
}

impl Command for ContentCommand {
    type Progress = ();
    type Prepared = Prepared;
    type Output = ContentOutput<Report>;
    type Error = OperationError;
}

pub(in crate::desktop::events::content) enum Prepared {
    Local(StagedLocal),
    Install(PendingDownload, StagedInstall),
    Remove(Vec<ContentSelection>, ContentRemoval),
    SetEnabled(ContentSelection, bool),
    Switch(PendingDownload, SwitchDownload),
    Upgrade(PendingDownload, Vec<StagedItem>),
}

pub(in crate::desktop::events::content) enum Report {
    Local(LocalReport),
    Install(ContentInstallReport),
    Remove(RemovalReport),
    SetEnabled(SetEnabledOutcome),
    Switch(SwitchReport),
    Upgrade(UpgradeReport),
}

pub(super) struct ContentHandler {
    tasks: Arc<ContentTasks>,
    downloads: DownloadCenter,
}

impl ContentHandler {
    pub(super) fn new(tasks: Arc<ContentTasks>, downloads: DownloadCenter) -> Self {
        Self { tasks, downloads }
    }

    async fn prepare(
        &self,
        event: &EventEnvelope<ContentCommand>,
        context: &CommandContext<()>,
    ) -> Result<Prepared, OperationError> {
        let command = event.payload();
        self.tasks
            .quiesce(command.instance.game_directory())
            .await?;
        match &command.request {
            ContentRequest::Local(items) => Self::stage_local(event, items, context).await,
            ContentRequest::Install(..) => {
                self.stage(command, context, DownloadTaskKind::ContentInstall)
                    .await
            }
            ContentRequest::Remove(items, mode) => Ok(Prepared::Remove(items.clone(), *mode)),
            ContentRequest::SetEnabled(item, enabled) => {
                Ok(Prepared::SetEnabled(item.clone(), *enabled))
            }
            ContentRequest::Switch(..) => {
                self.stage(command, context, DownloadTaskKind::ContentSwitch)
                    .await
            }
            ContentRequest::Upgrade(..) => {
                self.stage(command, context, DownloadTaskKind::ContentUpgrade)
                    .await
            }
        }
    }

    async fn stage_local(
        event: &EventEnvelope<ContentCommand>,
        items: &[LocalInstall],
        context: &CommandContext<()>,
    ) -> Result<Prepared, OperationError> {
        let trace = crate::desktop::events::trace(*event.metadata());
        let command = event.payload();
        let data = command.data.clone();
        let instance = command.instance.clone();
        let items = items.to_vec();
        let cancel = context.cancellation().clone();
        let stage = move || local::stage(&data, &instance, items, || cancel.is_cancelled());
        tokio::task::spawn_blocking(move || local::traced("content.stage_local", trace, stage))
            .await
            .map_err(|_| OperationError::Runtime)?
            .map(Prepared::Local)
    }

    async fn stage(
        &self,
        command: &ContentCommand,
        context: &CommandContext<()>,
        kind: DownloadTaskKind,
    ) -> Result<Prepared, OperationError> {
        let artwork = match &command.request {
            ContentRequest::Install(plan, _) => plan.download_summary(),
            request => request.artwork(&command.instance, &[]),
        };
        let title = artwork.item_names.first().cloned();
        let pending = PendingDownload::begin(
            &self.downloads,
            kind,
            &command.instance,
            title,
            context.cancellation().clone(),
            &self.tasks,
        )?;
        pending.stages()?.set_artwork(artwork);
        command.request.report_task_created()?;
        let cancellation = pending.stages()?.cancellation();
        tokio::select! {
            biased;
            () = cancellation.cancelled() => Err(OperationError::Cancelled),
            result = self.stage_downloads(command, &pending) => result.map(|staged| staged.with_owner(pending)),
        }
    }

    async fn stage_downloads(
        &self,
        command: &ContentCommand,
        pending: &PendingDownload,
    ) -> Result<Staged, OperationError> {
        let ContentCommand {
            data,
            instance,
            request,
        } = command;
        if let ContentRequest::Install(plan, _) = request {
            let (data, instance, plan, stages) = (
                data.clone(),
                instance.clone(),
                plan.clone(),
                pending.stages()?,
            );
            return prepare_install(data, instance, plan, stages)
                .await
                .map(Staged::Install);
        }
        let listed = self
            .tasks
            .read_list(runtime().ok_or(OperationError::Runtime)?, data, instance)
            .await?;
        let (data, instance, stages) = (data.clone(), instance.clone(), pending.stages()?);
        stages.set_artwork(request.artwork(&instance, &listed.entries));
        match request {
            ContentRequest::Switch(selection, version) => {
                let (selection, version) = (selection.clone(), version.clone());
                let enabled = axlauncher_instance_content::enabled_projects(&listed.entries);
                on_remote(move || stage_switch(data, instance, selection, version, enabled, stages))
                    .await
                    .map(|result| Staged::Switch(result.map(Box::new)))
                    .map_err(Into::into)
            }
            ContentRequest::Upgrade(items) => {
                let items = items.clone();
                on_remote(move || upgrade::prepare(data, instance, items, listed.entries, stages))
                    .await
                    .map(Staged::Upgrade)
                    .map_err(Into::into)
            }
            _ => Err(OperationError::Runtime),
        }
    }
}

impl Handler<ContentCommand> for ContentHandler {
    fn handle<'work>(
        &'work self,
        command: &'work EventEnvelope<ContentCommand>,
        context: CommandContext<()>,
        prepared: &'work mut Option<Prepared>,
    ) -> BoxFuture<'work, Result<HandlerOutcome, OperationError>> {
        Box::pin(async move {
            let shutdown = self.tasks.shutdown();
            *prepared = Some(tokio::select! {
                biased;
                () = context.cancellation().cancelled() => return Err(OperationError::Cancelled),
                () = shutdown.cancelled() => return Err(OperationError::Cancelled),
                result = self.prepare(command, &context) => result?,
            });
            Ok(HandlerOutcome::Continue)
        })
    }
}

type SwitchDownload = Result<Box<StagedReplacement>, SwitchOutcome>;

enum Staged {
    Install(StagedInstall),
    Switch(SwitchDownload),
    Upgrade(Vec<StagedItem>),
}

impl Staged {
    fn with_owner(self, owner: PendingDownload) -> Prepared {
        match self {
            Self::Install(staged) => Prepared::Install(owner, staged),
            Self::Switch(result) => Prepared::Switch(owner, result),
            Self::Upgrade(result) => Prepared::Upgrade(owner, result),
        }
    }
}

#[cfg(test)]
#[path = "../../../../../../../tests/backend/core/src/desktop/events/content/operations/command.rs"]
mod tests;
