// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

mod body;
use crate::banner_designer::{BannerDesigner, Dialog};
use crate::i18n::tr;
use axlauncher_core::desktop::banner_designer::{
    BannerCommandOptions, BannerDesign, BannerExportFormat, BannerGameVersion, save_export,
    to_design_json, to_give_command, to_item_data,
};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    AnyElement, App, AsyncApp, ClipboardItem, Context, DesignIcon, DialogFooter, QuietDialog,
    WeakEntity, Window, div, h_flex, open_quiet_dialog, px, secondary_button,
};
use std::{path::PathBuf, time::Duration};

const FORMATS: [BannerExportFormat; 3] = [
    BannerExportFormat::Give,
    BannerExportFormat::Data,
    BannerExportFormat::Json,
];
const EXPORT_FEEDBACK_DELAY: Duration = Duration::from_millis(1500);
const VERSIONS: [BannerGameVersion; 3] = [
    BannerGameVersion::Modern,
    BannerGameVersion::ItemNbt,
    BannerGameVersion::Classic,
];

impl BannerDesigner {
    pub(crate) fn show_export(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        BannerDesigner::show_export_dialog(self, window, cx);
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
        self.dialog_task = None;
        self.export_feedback = None;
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

    fn clear_export_flags(&mut self, cx: &mut Context<'_, Self>) {
        self.export_saved = false;
        self.export_copied = false;
        cx.notify();
    }

    fn schedule_export_clear(&mut self, cx: &mut Context<'_, Self>) {
        self.export_feedback = Some(cx.spawn(async move |view, cx| {
            cx.background_executor().timer(EXPORT_FEEDBACK_DELAY).await;
            view.update(cx, Self::clear_export_flags)
                .unwrap_or_else(|_| tracing::debug!("Banner designer closed"));
        }));
    }
}

impl BannerDesigner {
    fn show_export_dialog(this: &mut Self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if this.design.is_none() {
            return;
        }
        this.dialog = Some(Dialog::Export);
        this.reset_export_feedback();
        let view = cx.entity().downgrade();
        let closed = view.clone();
        open_quiet_dialog(window, cx, move |dialog, _, cx| {
            Self::build_export_dialog(dialog, &view, &closed, cx)
        });
    }

    fn build_export_dialog(
        dialog: QuietDialog,
        view: &WeakEntity<Self>,
        closed: &WeakEntity<Self>,
        cx: &mut App,
    ) -> QuietDialog {
        let Some(entity) = view.upgrade() else {
            return dialog;
        };
        let this = entity.read(cx);
        let Some(design) = this.design.clone() else {
            return dialog;
        };
        let code = this.export_code(&design);
        let close = Self::cancel_button(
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
            .child(Self::save_button(this, &code, view.clone(), cx))
            .child(close);
        let closed = closed.clone();
        dialog
            .title(tr(cx, "banner-designer.export.title"))
            .w(px(800.))
            .child(Self::export_body(this, &design, &code, view.clone(), cx))
            .footer(DialogFooter::new().child(actions))
            .on_close(move |_, _, cx| Self::close_dialog_view(&closed, cx))
    }
}

impl BannerDesigner {
    fn save_button(this: &Self, code: &str, view: WeakEntity<Self>, cx: &App) -> AnyElement {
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
        secondary_button("banner-export-save", false, cx)
            .debug_selector(|| "banner-export-save".into())
            .icon(icon)
            .label(tr(cx, key))
            .on_click(move |_, window, cx| {
                BannerDesigner::choose_export_path(
                    &view,
                    start.clone(),
                    format,
                    text.clone(),
                    window,
                    cx,
                )
            })
            .into_any_element()
    }
}

impl BannerDesigner {
    fn choose_export_path(
        view: &WeakEntity<Self>,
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
        let Some(entity) = view.upgrade() else {
            return;
        };
        let prompt = axlauncher_ui::choose_save_path(&start, name, cx);
        let view = view.clone();
        let task = window.spawn(cx, async move |cx| {
            Self::write_chosen_export(view, prompt.await, text, cx).await;
        });
        entity.update(cx, |this, _| this.dialog_task = Some(task));
    }

    async fn write_export_file(path: PathBuf, text: String, cx: &AsyncApp) -> Result<(), String> {
        cx.background_spawn(async move { save_export(&path, &text) })
            .await
    }

    async fn write_chosen_export(
        view: WeakEntity<Self>,
        chosen: Result<Option<PathBuf>, String>,
        text: String,
        cx: &mut AsyncApp,
    ) {
        let result = match chosen {
            Ok(Some(path)) => Self::write_export_file(path, text, cx).await,
            Ok(None) => return,
            Err(error) => Err(error),
        };
        view.update_in(cx, |this, _, cx| this.finish_save(result, cx))
            .unwrap_or_else(|_| tracing::debug!("Banner designer closed"));
    }
}

impl BannerDesigner {
    fn change_format(view: &WeakEntity<Self>, index: usize, cx: &mut App) {
        if let Some(entity) = view.upgrade() {
            entity.update(cx, |this, cx| this.change_export_format(index, cx));
        }
    }
}

impl BannerDesigner {
    fn change_version(view: &WeakEntity<Self>, index: usize, cx: &mut App) {
        if let Some(entity) = view.upgrade() {
            entity.update(cx, |this, cx| this.change_export_version(index, cx));
        }
    }
}

impl BannerDesigner {
    fn copy_code(view: &WeakEntity<Self>, text: String, cx: &mut App) {
        if let Some(entity) = view.upgrade() {
            entity.update(cx, |this, cx| this.copy_export(text, cx));
        }
    }
}
