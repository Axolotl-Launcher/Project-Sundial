// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! A shared Minecraft directory has one set of saves, even with several launcher profiles.

use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use axlauncher_core::desktop::{
    instance_model::{Instance, InstanceId},
    launching::quick::{self, Inventory},
};
use axlauncher_ui::{App, Context, Task};
use futures::{Stream, StreamExt, stream};

use crate::panel::instances::InstancesState;

use super::RootView;

/// Interval for scanning local instances in the home panel.
const SCAN_INTERVAL: std::time::Duration = Duration::from_secs(60);

type ScanResult = (PathBuf, std::io::Result<Inventory>);

#[derive(Default)]
pub(super) struct Inventories {
    folders: BTreeMap<PathBuf, Folder>,
    task: Option<Task<()>>,
}

#[derive(Default)]
struct Folder {
    members: Vec<(InstanceId, u64)>,
    inventory: Inventory,
    scanned: Option<Instant>,
}

impl Folder {
    fn synchronize(&mut self, members: Vec<(InstanceId, u64)>) -> bool {
        if self.members == members {
            return false;
        }
        *self = Self {
            members,
            ..Self::default()
        };
        true
    }

    fn snapshot(&self) -> Option<&Inventory> {
        self.scanned.map(|_| &self.inventory)
    }

    fn shared(&self) -> bool {
        self.members.len() > 1
    }

    fn needs_scan(&self) -> bool {
        self.scanned
            .is_none_or(|time| time.elapsed() >= SCAN_INTERVAL)
    }

    fn record(&mut self, result: std::io::Result<Inventory>) {
        self.inventory = result.unwrap_or_else(|error| Inventory {
            issue: Some(error.to_string()),
            ..Inventory::default()
        });
        self.scanned = Some(Instant::now());
    }
}

impl Inventories {
    pub(super) fn get(&self, entry: &Instance) -> Option<&Inventory> {
        self.folders
            .get(entry.location().working_directory())
            .and_then(Folder::snapshot)
    }

    pub(super) fn loading(&self) -> bool {
        self.task.is_some()
    }

    pub(super) fn shared(&self, root: &Path) -> bool {
        self.folders.get(root).is_some_and(Folder::shared)
    }

    fn scans(
        &mut self,
        instances: &InstancesState,
        rescan: bool,
        cx: &App,
    ) -> Option<impl Stream<Item = ScanResult> + Unpin + use<>> {
        let mut requests = self.requests(instances.entries(), rescan);
        if requests.is_empty() {
            return None;
        }
        let root = instances
            .selected()
            .map(|entry| entry.location().working_directory());
        requests.sort_by_key(|entry| Some(entry.location().working_directory()) != root);
        let background = cx.background_executor().clone();
        Some(
            stream::iter(requests)
                .map(move |entry| background.spawn(read_inventory(entry)))
                .buffer_unordered(3),
        )
    }

    fn requests<'a>(
        &mut self,
        instances: impl Iterator<Item = &'a Instance>,
        rescan: bool,
    ) -> Vec<Instance> {
        let mut groups = BTreeMap::new();
        for entry in instances {
            let root = entry.location().working_directory();
            let (_, members) = groups.entry(root).or_insert_with(|| (entry, Vec::new()));
            members.push((entry.id(), entry.play_sessions()));
        }
        let mut changed = self.folders.len() != groups.len();
        self.folders
            .retain(|root, _| groups.contains_key(root.as_path()));
        let mut pending = Vec::new();
        for (root, (entry, members)) in groups {
            let folder = self.folders.entry(root.to_owned()).or_default();
            changed |= folder.synchronize(members);
            pending.extend((rescan || folder.needs_scan()).then_some(entry));
        }
        if !rescan && !changed && self.loading() {
            return Vec::new();
        }
        self.task = None;
        pending.into_iter().cloned().collect()
    }
}

impl RootView {
    pub(super) fn refresh_inventories(&mut self, rescan: bool, cx: &mut Context<'_, Self>) {
        let cache = &mut self.home.inventories;
        let Some(scans) = cache.scans(&self.instances, rescan, cx) else {
            return;
        };
        cache.task = Some(cx.spawn(async move |view, cx| Self::scan(view, scans, cx).await));
    }

    fn receive_inventory(
        &mut self,
        root: &Path,
        result: std::io::Result<Inventory>,
        cx: &mut Context<'_, Self>,
    ) {
        let Some(folder) = self.home.inventories.folders.get_mut(root) else {
            return;
        };
        folder.record(result);
        cx.notify();
    }

    async fn scan(
        view: axlauncher_ui::WeakEntity<RootView>,
        mut scans: impl Stream<Item = ScanResult> + Unpin,
        cx: &mut axlauncher_ui::AsyncApp,
    ) {
        while let Some((root, result)) = scans.next().await {
            view.update(cx, |view, cx| view.receive_inventory(&root, result, cx))
                .unwrap_or_else(|error| tracing::debug!(%error, "Home closed"));
        }
        view.update(cx, |view, cx| {
            view.home.inventories.task = None;
            cx.notify();
        })
        .unwrap_or_else(|error| tracing::debug!(%error, "Home closed"));
    }
}

async fn read_inventory(entry: Instance) -> ScanResult {
    let root = entry.location().working_directory().to_owned();
    (root, quick::inventory(&entry))
}
