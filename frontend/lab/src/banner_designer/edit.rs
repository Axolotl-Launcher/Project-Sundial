// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Design edits: opening, committing, undo and redo, layers and colors.

use super::BannerDesigner;
use super::persist::PendingWrite;
use axlauncher_core::desktop::banner_designer::{
    BannerColorReplaceOptions, BannerDesign, BannerExportFormat, BannerGameVersion, BannerLayer,
    BannerPattern, DesignHistory, DyeColor, ExportPreference, replace_banner_colors,
};
use axlauncher_ui::Context;

impl BannerDesigner {
    pub(super) fn open_design(&mut self, design: BannerDesign, cx: &mut Context<'_, Self>) {
        self.design = Some(design);
        self.history = DesignHistory::default();
        self.editing_layer = None;
        self.dialog = None;
        self.drag = None;
        self.images.clear(cx);
        cx.notify();
    }

    pub(super) fn open_recent(&mut self, index: usize, cx: &mut Context<'_, Self>) {
        let Some(record) = self.recent.get(index) else {
            return;
        };
        let design = record.design.clone();
        self.open_design(design, cx);
    }

    pub(super) fn exit_editor(&mut self, cx: &mut Context<'_, Self>) {
        self.remember_design(cx);
        self.design = None;
        self.history = DesignHistory::default();
        self.editing_layer = None;
        self.dialog = None;
        self.drag = None;
        self.images.clear(cx);
        cx.notify();
    }

    /// Replaces the design and remembers the state it replaced, so it can be undone.
    pub(super) fn commit(&mut self, next: BannerDesign, cx: &mut Context<'_, Self>) {
        let Some(current) = &self.design else {
            return;
        };
        if current == &next {
            return;
        }
        self.history.record(current.clone());
        self.design = Some(next);
        self.images.clear(cx);
        cx.notify();
    }

    pub(super) fn undo(&mut self, cx: &mut Context<'_, Self>) {
        let Some(current) = self.design.clone() else {
            return;
        };
        let Some(previous) = self.history.undo(current) else {
            return;
        };
        self.design = Some(previous);
        self.editing_layer = None;
        self.images.clear(cx);
        cx.notify();
    }

    pub(super) fn redo(&mut self, cx: &mut Context<'_, Self>) {
        let Some(current) = self.design.clone() else {
            return;
        };
        let Some(next) = self.history.redo(current) else {
            return;
        };
        self.design = Some(next);
        self.editing_layer = None;
        self.images.clear(cx);
        cx.notify();
    }

    pub(super) fn apply_layer(
        &mut self,
        pattern: BannerPattern,
        color: DyeColor,
        cx: &mut Context<'_, Self>,
    ) {
        let Some(design) = self.design.clone() else {
            return;
        };
        let layer = BannerLayer { pattern, color };
        let next = match self.editing_layer {
            Some(index) if index < design.layers.len() => {
                let mut next = design;
                next.layers[index] = layer;
                Some(next)
            }
            Some(_) => None,
            None if !design.at_layer_limit() => {
                let mut next = design;
                next.layers.push(layer);
                Some(next)
            }
            None => None,
        };
        self.editing_layer = None;
        self.dialog = None;
        if let Some(next) = next {
            self.commit(next, cx);
        } else {
            cx.notify();
        }
    }

    pub(super) fn remove_layer(&mut self, index: usize, cx: &mut Context<'_, Self>) {
        let Some(design) = self.design.clone() else {
            return;
        };
        if index >= design.layers.len() {
            return;
        }
        let mut next = design;
        next.layers.remove(index);
        self.commit(next, cx);
    }

    /// Moves the layer at display index `from` to display index `to`, both top-first.
    pub(super) fn reorder(&mut self, from: usize, to: usize, cx: &mut Context<'_, Self>) {
        let Some(design) = self.design.clone() else {
            return;
        };
        let len = design.layers.len();
        if from == to || from >= len || to >= len {
            return;
        }
        let mut ordered = design.layers;
        ordered.reverse();
        let moved = ordered.remove(from);
        ordered.insert(to, moved);
        ordered.reverse();
        let next = BannerDesign {
            base_color: design.base_color,
            layers: ordered,
        };
        self.commit(next, cx);
    }

    pub(super) fn set_base_color(&mut self, color: DyeColor, cx: &mut Context<'_, Self>) {
        let Some(design) = self.design.clone() else {
            return;
        };
        if design.base_color == color {
            return;
        }
        let next = BannerDesign {
            base_color: color,
            ..design
        };
        self.commit(next, cx);
    }

    pub(super) fn replace_colors(
        &mut self,
        options: BannerColorReplaceOptions,
        cx: &mut Context<'_, Self>,
    ) {
        let Some(design) = &self.design else {
            return;
        };
        let Some(next) = replace_banner_colors(design, &options) else {
            return;
        };
        self.commit(next, cx);
    }

    pub(super) fn set_export(
        &mut self,
        format: BannerExportFormat,
        version: BannerGameVersion,
        cx: &mut Context<'_, Self>,
    ) {
        if self.export_format == format && self.export_version == version {
            return;
        }
        self.local_epoch += 1;
        self.export_format = format;
        self.export_version = version;
        self.export_failed = false;
        self.enqueue_write(
            PendingWrite::Export(ExportPreference { format, version }),
            cx,
        );
        cx.notify();
    }
}
