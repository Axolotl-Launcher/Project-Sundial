// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use axlauncher_core::desktop::bootstrap::DataRoot;
use axlauncher_core::desktop::events::{EventOrigin, EventScope, ReserveError};
use axlauncher_core::desktop::settings::{MaximumHeap, SettingsSnapshot};
use axlauncher_core::desktop::{
    instance_model::{Instance, InstanceId, InstanceRoot},
    instance_settings::{InstanceHeap, InstanceTarget, submit_heap},
    instances::{DesktopInstances, InstanceSelection},
    launching::LaunchJob,
};
use axlauncher_ui::{Context, Entity, Window};

use crate::discover::InstanceChoice;
use crate::i18n::tr;

use super::{RootView, java::memory::MemoryEditor, memory_edits::MemoryScope};

mod actions;
pub(super) use actions::LaunchBlock;
pub(super) mod crash_dialog;
mod discovery;
mod launch_session;
pub(super) use discovery::InstancesState;
mod changes;
mod creating;
pub(super) use creating::Creating;
mod content_index;
mod export;
pub(super) use content_index::{
    BrowseContent, ContentFeedback, ContentIndexDebug, OpenContentProject, discover_project,
};
pub(in crate::panel) use export::ExportRun;
mod folders;
mod instance_row;
pub(super) use instance_row::{loader_kind, loader_label, loader_row};
#[cfg(feature = "dev-tools")]
pub(super) mod launch;
mod library;
mod screenshots;
pub(super) use library::Library;
pub(super) use screenshots::Screenshots;
mod filters;
mod rename;
mod upgrade;

pub(super) enum Workflow {
    Upgrade(InstanceId, axlauncher_ui::Entity<upgrade::UpgradeEditor>),
    Export(
        InstanceId,
        axlauncher_ui::Entity<crate::modpacks::export::ExportPage>,
    ),
}

pub(super) use instance_row::RowAction;

struct InstanceMemoryEdit {
    paths: DataRoot,
    scope: MemoryScope,
    directory: PathBuf,
    id: InstanceId,
}

pub(super) type InstanceBindings = HashMap<EventScope, changes::InstanceSubscriptions>;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum InstanceOperation {
    Install,
    Delete,
    Rename,
    Isolation,
}

#[derive(Default)]
pub(super) struct InstanceOperations(HashMap<PathBuf, InstanceOperation>);

impl InstanceOperations {
    pub(super) fn is(&self, directory: &Path, operation: InstanceOperation) -> bool {
        self.0.get(directory).copied() == Some(operation)
    }

    pub(super) fn begin(&mut self, directory: PathBuf, operation: InstanceOperation) {
        self.0.insert(directory, operation);
    }

    pub(super) fn finish(&mut self, directory: &Path, operation: InstanceOperation) {
        if self.is(directory, operation) {
            self.0.remove(directory);
        }
    }
}

#[cfg(test)]
#[path = "../../../../tests/frontend/app/src/panel/instances.rs"]
mod tests;

impl RootView {
    pub(in crate::panel) fn check_instance_directories(&mut self, cx: &mut Context<'_, Self>) {
        let Some(paths) = self.paths.clone() else {
            return;
        };
        if !self.instances.checking_directories() {
            self.invalidate_missed_roots(&paths);
        }
        self.instances
            .begin_directory_check(|check| Self::read_directories(&self.events, paths, check, cx));
    }

    fn record_instance_scans(
        &mut self,
        scans: impl IntoIterator<Item = (InstanceRoot, Option<std::num::NonZeroU64>)>,
    ) {
        let Some(paths) = &self.paths else {
            return;
        };
        let bindings = &mut self.instance_subscriptions;
        for (root, version) in scans {
            let scope = root.scope(paths, &self.events);
            bindings
                .entry(scope)
                .and_modify(|binding| binding.record_scan(version));
        }
    }

    pub(super) fn java_write_pending(&self, instance: &Instance, cx: &Context<'_, Self>) -> bool {
        self.java
            .read(cx)
            .write_pending(&super::java::preference_owner(instance))
    }

    pub(super) fn desktop_instances(&self) -> Option<DesktopInstances> {
        Some(DesktopInstances::new(self.paths.clone()?, &self.events))
    }

    pub(super) fn selected_instance_id(&self) -> Option<InstanceId> {
        self.instances.selected().map(Instance::id)
    }

    fn root_for(&self, instance: &Instance) -> InstanceRoot {
        SettingsSnapshot::instance_roots(self.settings.as_ref())
            .find(|root| instance.location().belongs_to(root))
            .unwrap_or(InstanceRoot::Workspace)
    }

    fn selected_root(&self) -> InstanceRoot {
        self.instances
            .selected()
            .map_or(InstanceRoot::Workspace, |entry| self.root_for(entry))
    }

    pub(super) fn publish_instance_selection(
        &self,
        previous: Option<InstanceId>,
        origin: EventOrigin,
    ) -> Result<bool, ReserveError> {
        let Some(paths) = &self.paths else {
            return Ok(false);
        };
        let selected = self.instances.selected();
        let root = self.selected_root();
        let Some(event) = InstanceSelection::prepare(
            &root,
            paths,
            &self.events,
            previous,
            selected.map(Instance::id),
            origin,
        )?
        else {
            return Ok(false);
        };
        event.applied();
        Ok(true)
    }

    pub(crate) fn select_instance(&mut self, directory: PathBuf, cx: &mut Context<'_, Self>) {
        if self.instances.is_selected(&directory) {
            return;
        }
        let Some((paths, target)) = self.paths.as_ref().zip(self.instances.find(&directory)) else {
            return;
        };
        let root = self.root_for(target);
        let scope = root.scope(paths, &self.events);
        let revision = root.state_version(paths, &self.events);
        let previous = self.selected_instance_id().filter(|id| *id != target.id());
        let event = match InstanceSelection::prepare(
            &root,
            paths,
            &self.events,
            previous,
            Some(target.id()),
            EventOrigin::User,
        ) {
            Ok(event) => event,
            Err(error) => {
                self.show_operation_error(error.to_string());
                cx.notify();
                return;
            }
        };
        if !self.instances.select(&directory) {
            return;
        }
        if let Some(subscription) = self.instance_subscriptions.get_mut(&scope) {
            subscription.record_selection(revision);
        }
        if let Some(event) = event {
            event.applied();
        }
        self.instance_selection_changed(cx);
    }

    pub(in crate::panel) fn launch_job(
        &self,
        entry: &Instance,
        player_name: String,
    ) -> Option<LaunchJob> {
        LaunchJob::for_data_root(
            self.paths.as_ref()?,
            entry,
            player_name,
            self.settings.as_ref(),
        )
    }

    fn instance_memory_editor(
        &self,
        entry: &Instance,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Option<Entity<MemoryEditor>> {
        let saved = entry.game()?.memory();
        let edit = InstanceMemoryEdit {
            paths: self.paths.clone()?,
            scope: self.memory_edits.scope(),
            directory: entry.location().directory().to_owned(),
            id: entry.id(),
        };
        let view = cx.weak_entity();
        let editor = MemoryEditor::instance(
            saved,
            self.settings.as_ref(),
            window,
            cx,
            move |expected, heap, cx| {
                Self::start_instance_memory_edit(&edit, &view, expected, heap, cx)
            },
        );
        let root = cx.entity();
        let id = entry.id();
        let directory = entry.location().directory().to_owned();
        let sync = move |editor: &mut MemoryEditor,
                         root: Entity<Self>,
                         window: &mut Window,
                         cx: &mut Context<'_, MemoryEditor>| {
            let view = root.read(cx);
            let present = view
                .instances
                .find(&directory)
                .is_some_and(|entry| entry.id() == id);
            let global = view.settings.as_ref().map(SettingsSnapshot::memory);
            editor.sync_instance(global, !present || view.settings_readonly(), window, cx);
        };
        editor.update(cx, |_, cx| cx.observe_in(&root, window, sync).detach());
        Some(editor)
    }

    fn start_instance_memory_edit(
        edit: &InstanceMemoryEdit,
        view: &axlauncher_ui::WeakEntity<RootView>,
        expected: Option<MaximumHeap>,
        heap: Option<MaximumHeap>,
        cx: &mut axlauncher_ui::App,
    ) -> Result<super::memory_edits::MemorySave, String> {
        view.update(cx, |view, cx| {
            view.commit_instance_memory_edit(edit, expected, heap, cx)
        })
        .map_err(|error| error.to_string())?
    }

    fn commit_instance_memory_edit(
        &mut self,
        edit: &InstanceMemoryEdit,
        expected: Option<MaximumHeap>,
        heap: Option<MaximumHeap>,
        cx: &mut Context<'_, Self>,
    ) -> Result<super::memory_edits::MemorySave, String> {
        if self.settings_readonly()
            || self.instance_folder_is_busy(&edit.directory)
            || !edit.scope.matches(&self.memory_edits.scope())
        {
            return Err(tr(cx, "instances.memory.instance-changed").into());
        }
        let target = self
            .instances
            .find(&edit.directory)
            .filter(|entry| entry.id() == edit.id && entry.game().is_some())
            .and_then(|entry| InstanceTarget::for_root(entry, &edit.paths))
            .map(|target| Arc::new(target.with_expected_heap(expected)))
            .ok_or_else(|| tr(cx, "instances.memory.instance-changed").to_owned())?;
        let paths = edit.paths.clone();
        let choice = heap.map_or(InstanceHeap::Inherit, |heap| {
            InstanceHeap::ManualMib(heap.mib())
        });
        let selected = target.clone();
        let edited = target;
        let events = self.events.clone();
        Ok(self.save_memory(
            edit.scope.clone(),
            cx,
            move |cancel| async move {
                submit_heap(selected, paths, events, choice, cancel)
                    .await
                    .map_err(|error| error.to_string())
            },
            move |view, _, cx| view.verify_instance_memory(&edited, cx),
        ))
    }

    fn verify_instance_memory(
        &self,
        target: &InstanceTarget,
        cx: &axlauncher_ui::App,
    ) -> Result<(), String> {
        self.instances
            .find(target.directory())
            .filter(|entry| target.matches(entry))
            .map(|_| ())
            .ok_or_else(|| tr(cx, "instances.memory.instance-changed").into())
    }
}

impl RootView {
    pub(in crate::panel) fn sync_content_destinations(&mut self, cx: &mut Context<'_, Self>) {
        self.sync_modpack_context(cx);
        let choices = self
            .instances
            .entries()
            .filter_map(content_choice)
            .collect::<Vec<_>>();
        let service = self
            .paths
            .clone()
            .map(|paths| self.content_client.bind(paths));
        self.discover.update(cx, |view, cx| {
            view.set_instance_choices(choices, service, cx)
        });
    }
}

fn content_choice(entry: &Instance) -> Option<InstanceChoice> {
    let instance = entry.content_instance()?;
    let version = entry.game()?.base()?.to_string();
    let kind = loader_kind(entry);
    Some(InstanceChoice {
        instance,
        name: entry.name().to_owned(),
        loader_kind: kind.to_owned(),
        loader: loader_label(kind),
        version,
    })
}
