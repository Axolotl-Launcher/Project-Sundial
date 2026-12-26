// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Recent-design and export-preference persistence through the State owner.

use super::BannerDesigner;
use axlauncher_core::desktop::banner_designer::{
    BannerDesign, BannerExportFormat, BannerGameVersion, ExportPreference, RecentBanner,
};
use axlauncher_core::desktop::data::DataRoot;
use axlauncher_ui::{AppContext, Context};
use std::{
    collections::VecDeque,
    time::{SystemTime, UNIX_EPOCH},
};

/// A document edit queued so the State owner sees them in user order.
pub(super) enum PendingWrite {
    Record {
        id: String,
        saved_at: u64,
        design: BannerDesign,
    },
    Remove(String),
    Clear,
    Export(ExportPreference),
}

impl PendingWrite {
    fn apply(self, state: &mut axlauncher_core::desktop::banner_designer::BannerDesignerState) {
        match self {
            Self::Record {
                id,
                saved_at,
                design,
            } => state.record_recent(id, saved_at, design),
            Self::Remove(id) => state.remove_recent(&id),
            Self::Clear => state.clear_recent(),
            Self::Export(preference) => state.set_export(preference),
        }
    }
}

fn apply_write(
    root: DataRoot,
    write: PendingWrite,
) -> Result<
    axlauncher_core::desktop::banner_designer::BannerDesignerState,
    axlauncher_core::desktop::banner_designer::BannerDesignerError,
> {
    axlauncher_core::desktop::banner_designer::update(&root, move |state| write.apply(state))
}

pub(super) struct WriteQueue {
    pub(super) pending: VecDeque<(DataRoot, PendingWrite)>,
    pub(super) running: bool,
    pub(super) active_root: Option<DataRoot>,
}

impl WriteQueue {
    fn has_pending_for(&self, root: &DataRoot) -> bool {
        self.active_root
            .as_ref()
            .is_some_and(|active| active.same_content_scope(root))
            || self
                .pending
                .iter()
                .any(|(pending, _)| pending.same_content_scope(root))
    }
}

fn apply_loaded<C: AppContext>(
    view: axlauncher_ui::WeakEntity<BannerDesigner>,
    epoch: u64,
    local: u64,
    read_root: DataRoot,
    result: Result<
        axlauncher_core::desktop::banner_designer::BannerDesignerState,
        axlauncher_core::desktop::banner_designer::BannerDesignerError,
    >,
    cx: &mut C,
) {
    view.update(cx, |this, cx| {
        this.recent_loaded(epoch, local, read_root, result, cx)
    })
    .unwrap_or_else(|error| tracing::debug!(%error, "Banner designer closed"));
}

fn apply_written<C: AppContext>(
    view: axlauncher_ui::WeakEntity<BannerDesigner>,
    root: DataRoot,
    result: Result<
        axlauncher_core::desktop::banner_designer::BannerDesignerState,
        axlauncher_core::desktop::banner_designer::BannerDesignerError,
    >,
    cx: &mut C,
) {
    view.update(cx, |this, cx| this.finish_write(root, result, cx))
        .unwrap_or_else(|error| tracing::debug!(%error, "Banner designer closed"));
}

impl BannerDesigner {
    pub(super) fn load_recent(&mut self, cx: &mut Context<'_, Self>) {
        self.load_epoch += 1;
        let epoch = self.load_epoch;
        let local = self.local_epoch;
        let Some(root) = self.root.clone() else {
            self.recent.clear();
            self.loaded_root = None;
            cx.notify();
            return;
        };
        let read_root = root.clone();
        let task =
            cx.background_spawn(
                async move { axlauncher_core::desktop::banner_designer::load(&root) },
            );
        cx.spawn(async move |view, cx| {
            let result = task.await;
            apply_loaded(view, epoch, local, read_root, result, cx);
        })
        .detach();
    }

    pub(super) fn recent_loaded(
        &mut self,
        epoch: u64,
        local: u64,
        read_root: DataRoot,
        result: Result<
            axlauncher_core::desktop::banner_designer::BannerDesignerState,
            axlauncher_core::desktop::banner_designer::BannerDesignerError,
        >,
        cx: &mut Context<'_, Self>,
    ) {
        if epoch != self.load_epoch {
            return;
        }
        if local != self.local_epoch || self.writes.has_pending_for(&read_root) {
            // Local edits or queued writes for this root already own the state.
            self.loaded_root = self.root.clone();
            cx.notify();
            return;
        }
        match result {
            Ok(state) => {
                self.loaded_root = self.root.clone();
                self.apply_loaded_state(state);
            }
            Err(error) => {
                tracing::warn!(%error, "Could not read the banner designer document");
                self.recent.clear();
            }
        }
        cx.notify();
    }

    pub(super) fn apply_loaded_state(
        &mut self,
        state: axlauncher_core::desktop::banner_designer::BannerDesignerState,
    ) {
        self.recent = state.recent;
        let export = state.export.unwrap_or(ExportPreference {
            format: BannerExportFormat::default(),
            version: BannerGameVersion::default(),
        });
        self.export_format = export.format;
        self.export_version = export.version;
    }

    pub(super) fn enqueue_write(&mut self, write: PendingWrite, cx: &mut Context<'_, Self>) {
        let Some(root) = self.root.clone() else {
            return;
        };
        self.writes.pending.push_back((root, write));
        self.next_write(cx);
    }

    fn next_write(&mut self, cx: &mut Context<'_, Self>) {
        if self.writes.running {
            return;
        }
        let Some((root, write)) = self.writes.pending.pop_front() else {
            return;
        };
        self.writes.running = true;
        self.writes.active_root = Some(root.clone());
        let root_for_result = root.clone();
        let task = cx.background_spawn(async move { apply_write(root, write) });
        cx.spawn(async move |view, cx| {
            let result = task.await;
            apply_written(view, root_for_result, result, cx);
        })
        .detach();
    }

    fn finish_write(
        &mut self,
        root: DataRoot,
        result: Result<
            axlauncher_core::desktop::banner_designer::BannerDesignerState,
            axlauncher_core::desktop::banner_designer::BannerDesignerError,
        >,
        cx: &mut Context<'_, Self>,
    ) {
        self.writes.active_root = None;
        self.writes.running = false;
        if let Err(error) = result {
            tracing::warn!(%error, "Could not save the banner designer document");
        }
        self.next_write(cx);
        if !self.writes.has_pending_for(&root)
            && self
                .root
                .as_ref()
                .is_some_and(|current| current.same_content_scope(&root))
        {
            self.loaded_root = None;
            self.load_recent(cx);
        }
        cx.notify();
    }

    fn next_recent_id(&mut self) -> (String, u64) {
        self.sequence += 1;
        let millis = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64;
        (format!("banner-{millis:x}-{}", self.sequence), millis)
    }

    /// Keeps the banner being edited so it can be reopened from the start screen.
    pub(super) fn remember_design(&mut self, cx: &mut Context<'_, Self>) {
        let Some(design) = self.design.clone() else {
            return;
        };
        self.local_epoch += 1;
        let (id, saved_at) = self.next_recent_id();
        self.recent.retain(|entry| entry.design != design);
        self.recent.insert(
            0,
            RecentBanner {
                id: id.clone(),
                saved_at,
                design: design.clone(),
            },
        );
        self.recent
            .truncate(axlauncher_core::desktop::banner_designer::RECENT_LIMIT);
        self.enqueue_write(
            PendingWrite::Record {
                id,
                saved_at,
                design,
            },
            cx,
        );
    }

    pub(super) fn open_recent(&mut self, index: usize, cx: &mut Context<'_, Self>) {
        let Some(record) = self.recent.get(index) else {
            return;
        };
        let design = record.design.clone();
        self.open_design(design, cx);
    }

    pub(super) fn remove_recent(&mut self, id: String, cx: &mut Context<'_, Self>) {
        self.local_epoch += 1;
        self.recent.retain(|record| record.id != id);
        self.enqueue_write(PendingWrite::Remove(id), cx);
        cx.notify();
    }

    pub(super) fn clear_recent(&mut self, cx: &mut Context<'_, Self>) {
        self.local_epoch += 1;
        self.recent.clear();
        self.enqueue_write(PendingWrite::Clear, cx);
        cx.notify();
    }
}
