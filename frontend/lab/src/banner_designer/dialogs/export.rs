// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Export dialog: give command, item data and design JSON in three game dialects.

use super::{cancel_button, dialog_closed};
mod body;
use crate::banner_designer::{BannerDesigner, Dialog};
use crate::i18n::tr;
use axlauncher_core::desktop::banner_designer::{
    BannerCommandOptions, BannerDesign, BannerExportFormat, BannerGameVersion, save_export,
    to_design_json, to_give_command, to_item_data,
};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    AnyElement, App, ClipboardItem, Context, DesignIcon, DialogFooter, WeakEntity, Window, div,
    h_flex, open_quiet_dialog, px, secondary_button,
};
use body::export_body;
use std::{path::PathBuf, time::Duration};

const FORMATS: [BannerExportFormat; 3] = [
    BannerExportFormat::Give,
    BannerExportFormat::Data,
    BannerExportFormat::Json,
];
const VERSIONS: [BannerGameVersion; 3] = [
    BannerGameVersion::Modern,
    BannerGameVersion::ItemNbt,
    BannerGameVersion::Classic,
];

impl BannerDesigner {
    pub(crate) fn show_export(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        show_export_dialog(self, window, cx);
    }

    fn export_code(&self, design: &BannerDesign) -> String {
        match self.export_format {
            BannerExportFormat::Json => to_design_json(design),
            BannerExportFormat::Give => to_give_command(
                design,
                &BannerCommandOptions {
                    version: self.export_version,
                    ..BannerCommandOptions::default()
                },
            ),
            BannerExportFormat::Data => to_item_data(design, self.export_version),
        }
    }

    fn change_export_format(&mut self, index: usize, cx: &mut Context<'_, Self>) {
        let Some(format) = FORMATS.get(index).copied() else {
            return;
        };
        self.reset_export_feedback();
        let version = self.export_version;
        self.set_export(format, version, cx);
    }

    fn change_export_version(&mut self, index: usize, cx: &mut Context<'_, Self>) {
        let Some(version) = VERSIONS.get(index).copied() else {
            return;
        };
        self.reset_export_feedback();
        let format = self.export_format;
        self.set_export(format, version, cx);
    }

    fn reset_export_feedback(&mut self) {
        self.export_copied = false;
        self.export_saved = false;
        self.export_failed = false;
    }

    fn copy_export(&mut self, text: String, cx: &mut Context<'_, Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        self.export_copied = true;
        self.schedule_export_clear(cx);
        cx.notify();
    }

    fn finish_save(&mut self, result: Result<(), String>, cx: &mut Context<'_, Self>) {
        self.export_failed = result.is_err();
        self.export_saved = result.is_ok();
        if result.is_ok() {
            self.schedule_export_clear(cx);
        }
        cx.notify();
    }

    fn schedule_export_clear(&mut self, cx: &mut Context<'_, Self>) {
        self.export_timer += 1;
        let epoch = self.export_timer;
        cx.spawn(async move |view, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(1500))
                .await;
            let _ = view.update(cx, |this, cx| this.clear_export_flag(epoch, cx));
        })
        .detach();
    }

    fn clear_export_flag(&mut self, epoch: u64, cx: &mut Context<'_, Self>) {
        if self.export_timer == epoch {
            self.export_saved = false;
            self.export_copied = false;
            cx.notify();
        }
    }
}

fn show_export_dialog(
    this: &mut BannerDesigner,
    window: &mut Window,
    cx: &mut Context<'_, BannerDesigner>,
) {
    if this.design.is_none() {
        return;
    }
    this.dialog = Some(Dialog::Export);
    this.reset_export_feedback();
    this.export_timer += 1;
    let view = cx.entity().downgrade();
    let closed = view.clone();
    open_quiet_dialog(window, cx, move |dialog, _, cx| {
        let closed = closed.clone();
        let Some(entity) = view.upgrade() else {
            return dialog;
        };
        let this = entity.read(cx);
        let Some(design) = this.design.clone() else {
            return dialog;
        };
        let code = this.export_code(&design);
        let close = cancel_button(
            "banner-export-close",
            "banner-designer.export.close",
            view.clone(),
            cx,
        );
        let actions = h_flex()
            .w_full()
            .justify_between()
            .items_center()
            .gap_2()
            .child(save_button(this, &code, view.clone(), cx))
            .child(close);
        dialog
            .title(tr(cx, "banner-designer.export.title"))
            .w(px(800.))
            .child(export_body(this, &design, &code, view.clone(), cx))
            .footer(DialogFooter::new().child(actions))
            .on_close(move |_, _, cx| dialog_closed(&closed, cx))
    });
}

fn save_button(
    this: &BannerDesigner,
    code: &str,
    view: WeakEntity<BannerDesigner>,
    cx: &App,
) -> AnyElement {
    if code.is_empty() {
        return div().into_any_element();
    }
    let (key, icon) = if this.export_saved {
        ("banner-designer.export.saved", DesignIcon::Check)
    } else {
        ("banner-designer.export.save-file", DesignIcon::Save)
    };
    let format = this.export_format;
    let text = code.to_owned();
    let Some(root) = &this.root else {
        return div().into_any_element();
    };
    let start = root.workspace().to_path_buf();
    if !start.is_dir() {
        return div().into_any_element();
    }
    secondary_button("banner-export-save", false, cx)
        .debug_selector(|| "banner-export-save".into())
        .icon(icon)
        .label(tr(cx, key))
        .on_click(move |_, window, cx| {
            choose_export_path(&view, start.clone(), format, text.clone(), window, cx)
        })
        .into_any_element()
}

fn choose_export_path(
    view: &WeakEntity<BannerDesigner>,
    start: PathBuf,
    format: BannerExportFormat,
    text: String,
    window: &mut Window,
    cx: &mut App,
) {
    let name = if format == BannerExportFormat::Json {
        "banner-design.json"
    } else {
        "banner-item-data.txt"
    };
    let prompt = cx.prompt_for_new_path(&start, Some(name));
    let view = view.clone();
    let task = window.spawn(cx, async move |cx| {
        let chosen = prompt.await.ok().and_then(Result::ok).flatten();
        let Some(path) = chosen else {
            return;
        };
        let result = cx
            .background_spawn(async move { save_export(&path, &text) })
            .await;
        let _ = view.update_in(cx, |this, _, cx| this.finish_save(result, cx));
    });
    task.detach();
}

fn change_format(view: &WeakEntity<BannerDesigner>, index: usize, cx: &mut App) {
    if let Some(entity) = view.upgrade() {
        entity.update(cx, |this, cx| this.change_export_format(index, cx));
    }
}

fn change_version(view: &WeakEntity<BannerDesigner>, index: usize, cx: &mut App) {
    if let Some(entity) = view.upgrade() {
        entity.update(cx, |this, cx| this.change_export_version(index, cx));
    }
}

fn copy_code(view: &WeakEntity<BannerDesigner>, text: String, cx: &mut App) {
    if let Some(entity) = view.upgrade() {
        entity.update(cx, |this, cx| this.copy_export(text, cx));
    }
}
