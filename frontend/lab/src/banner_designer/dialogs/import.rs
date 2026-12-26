// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Import dialog: paste a give command, item data or design JSON, or open a file.

use super::{cancel_button, dialog_closed};
use crate::banner_designer::{BannerDesigner, Dialog, ImportMessage};
use crate::i18n::tr;
use axlauncher_core::desktop::banner_designer::{
    BannerParseError, BannerParseErrorCode, ImportFileError, parse_banner_text, read_import,
};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, App, Context, DesignIcon, DialogFooter, Div, SurfaceLevels, Textarea, WeakEntity,
    Window, WindowExt, choose_file, div, h_flex, open_quiet_dialog, primary_button, px, relative,
    secondary_button, v_flex,
};

impl BannerDesigner {
    pub(crate) fn show_import(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        show_import_dialog(self, window, cx);
    }
}

fn show_import_dialog(
    this: &mut BannerDesigner,
    window: &mut Window,
    cx: &mut Context<'_, BannerDesigner>,
) {
    this.dialog = Some(Dialog::Import);
    this.import_error = None;
    this.import_request += 1;
    this.import_text
        .update(cx, |input, cx| input.set_value("", window, cx));
    let view = cx.entity().downgrade();
    let closed = view.clone();
    open_quiet_dialog(window, cx, move |dialog, _, cx| {
        let closed = closed.clone();
        let Some(entity) = view.upgrade() else {
            return dialog;
        };
        let this = entity.read(cx);
        let open_file = secondary_button("banner-import-file", false, cx)
            .icon(DesignIcon::FileArchive)
            .label(tr(cx, "banner-designer.import.choose-file"))
            .on_click({
                let view = view.clone();
                move |_, window, cx| choose_import_file(&view, window, cx)
            });
        let cancel = cancel_button(
            "banner-import-cancel",
            "banner-designer.import.cancel",
            view.clone(),
            cx,
        );
        let disabled = this.import_text.read(cx).value().trim().is_empty();
        let selector = if disabled {
            "banner-import-confirm-disabled"
        } else {
            "banner-import-confirm"
        };
        let confirm = primary_button("banner-import-confirm", disabled, cx)
            .debug_selector(move || selector.into())
            .icon(DesignIcon::Download)
            .label(tr(cx, "banner-designer.import.confirm"))
            .on_click({
                let view = view.clone();
                move |_, window, cx| submit_import_view(&view, window, cx)
            });
        let actions = h_flex()
            .w_full()
            .justify_between()
            .items_center()
            .gap_2()
            .child(open_file)
            .child(h_flex().gap_2().child(cancel).child(confirm));
        dialog
            .title(tr(cx, "banner-designer.import.title"))
            .w(px(704.))
            .child(import_body(this, cx))
            .footer(DialogFooter::new().child(actions))
            .on_close(move |_, _, cx| dialog_closed(&closed, cx))
    });
}

fn submit_import_view(view: &WeakEntity<BannerDesigner>, window: &mut Window, cx: &mut App) {
    if let Some(entity) = view.upgrade() {
        entity.update(cx, |this, cx| this.submit_import(window, cx));
    }
}

impl BannerDesigner {
    pub(crate) fn submit_import(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let text = self.import_text.read(cx).value().to_string();
        match parse_banner_text(&text) {
            Ok(design) => {
                self.import_error = None;
                self.open_design(design, cx);
                window.close_dialog(cx);
                window.focus(&self.focus, cx);
            }
            Err(error) => {
                self.import_error = Some(ImportMessage::Parse(error));
                cx.notify();
            }
        }
    }

    fn apply_file_result(
        &mut self,
        request: u64,
        result: Result<String, ImportFileError>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if request != self.import_request || self.dialog != Some(Dialog::Import) {
            return;
        }
        match result {
            Ok(text) => {
                self.import_text
                    .update(cx, |input, cx| input.set_value(text, window, cx));
                self.import_error = None;
                self.submit_import(window, cx);
            }
            Err(ImportFileError::TooLarge) => {
                self.import_error = Some(ImportMessage::Parse(BannerParseError {
                    code: BannerParseErrorCode::TooLarge,
                    detail: None,
                }));
                cx.notify();
            }
            Err(ImportFileError::Unreadable(message)) => {
                tracing::warn!(%message, "Could not read the selected banner design file");
                self.import_error = Some(ImportMessage::File);
                cx.notify();
            }
        }
    }
}

fn import_body(this: &BannerDesigner, cx: &App) -> Div {
    let surfaces = SurfaceLevels::current(cx);
    let description = tr(cx, "banner-designer.import.description");
    let mut body = v_flex()
        .gap_3()
        .child(
            div()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child(description),
        )
        .child(
            div()
                .w_full()
                .h(px(160.))
                .rounded_md()
                .border_1()
                .border_color(surfaces.border)
                .bg(surfaces.raised)
                .overflow_hidden()
                .child(
                    Textarea::new(&this.import_text)
                        .accessibility_id("banner-import-text")
                        .aria_label(description)
                        .w_full()
                        .h(relative(1.)),
                ),
        );
    if let Some(message) = &this.import_error {
        body = body.child(
            div()
                .text_sm()
                .text_color(cx.theme().danger)
                .child(import_error_text(message.clone(), cx)),
        );
    }
    body
}

fn choose_import_file(view: &WeakEntity<BannerDesigner>, window: &mut Window, cx: &mut App) {
    let request = view
        .upgrade()
        .map(|entity| entity.read(cx).import_request)
        .unwrap_or_default();
    let selection = choose_file(tr(cx, "banner-designer.import.choose-file"), cx);
    let weak = view.clone();
    let task = window.spawn(cx, async move |cx| {
        let result = match selection.await {
            Ok(Some(path)) => cx.background_spawn(async move { read_import(&path) }).await,
            Ok(None) => return,
            Err(error) => {
                tracing::warn!(%error, "Could not choose a banner design file");
                Err(ImportFileError::Unreadable(error))
            }
        };
        let _ = weak.update_in(cx, |this, window, cx| {
            this.apply_file_result(request, result, window, cx)
        });
    });
    task.detach();
}

fn import_error_text(message: ImportMessage, cx: &App) -> String {
    match message {
        ImportMessage::File => tr(cx, "banner-designer.import.error.file").to_owned(),
        ImportMessage::Parse(error) => match error.code {
            BannerParseErrorCode::Empty => tr(cx, "banner-designer.import.error.empty").to_owned(),
            BannerParseErrorCode::Unsupported => {
                tr(cx, "banner-designer.import.error.unsupported").to_owned()
            }
            BannerParseErrorCode::TooLarge => {
                tr(cx, "banner-designer.import.error.too-large").to_owned()
            }
            BannerParseErrorCode::InvalidColor => crate::i18n::tr_args(
                cx,
                "banner-designer.import.error.color",
                &[("value", error.detail.as_deref().unwrap_or(""))],
            ),
            BannerParseErrorCode::InvalidPattern => crate::i18n::tr_args(
                cx,
                "banner-designer.import.error.pattern",
                &[("value", error.detail.as_deref().unwrap_or(""))],
            ),
            BannerParseErrorCode::InvalidData => {
                tr(cx, "banner-designer.import.error.data").to_owned()
            }
        },
    }
}
