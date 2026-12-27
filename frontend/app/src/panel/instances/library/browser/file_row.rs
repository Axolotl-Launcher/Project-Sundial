// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::{Browser, BrowserItem, InstanceFolder};
use crate::{byte_size::byte_size, i18n::tr};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, AnyElement, App, CheckboxState, ClickEvent, Context, DesignIcon, Div, Icon,
    IntoElement, Window, div, h_flex, px, quiet_row_checkbox,
};

impl Browser {
    pub(super) fn file_contents(
        &self,
        index: usize,
        highlight: bool,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Div {
        let checkbox =
            (self.origin == InstanceFolder::Files).then(|| self.file_checkbox(index, window, cx));
        file(&self.items[index], self.origin, checkbox, highlight, cx)
    }

    fn file_checkbox(
        &self,
        index: usize,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let item = &self.items[index];
        let state = if self.selection.contains(index) {
            CheckboxState::Checked
        } else {
            CheckboxState::Unchecked
        };
        let toggle = cx.listener(move |view, event, window, cx| {
            view.toggle_file(index, event, window, cx);
        });
        quiet_row_checkbox(
            format!("browser-select:{}", item.path().display()),
            item.name().to_owned(),
            state,
            false,
            window,
            cx,
        )
        .p_1()
        .flex_shrink_0()
        .on_change(move |_, event, window, cx| toggle(event, window, cx))
        .into_any_element()
    }

    fn toggle_file(
        &mut self,
        index: usize,
        event: &ClickEvent,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        cx.stop_propagation();
        if !event.is_keyboard() {
            self.focus.focus(window, cx);
        }
        let modifiers = event.modifiers();
        if modifiers.shift {
            self.selection.click(index, &self.visible, modifiers);
        } else {
            self.selection.toggle(index);
        }
        cx.notify();
    }
}

pub(super) enum FileTarget {
    Preview,
    System,
    Reveal,
}

pub(super) fn file_target(name: &str, origin: InstanceFolder) -> FileTarget {
    let path = std::path::Path::new(name);
    if axlauncher_lab::is_schematic(path) {
        return FileTarget::Preview;
    }
    // Instance folders can contain runnable mods and scripts. Only open known documents.
    const DOCUMENTS: &[&str] = &[
        "txt",
        "log",
        "md",
        "csv",
        "json",
        "json5",
        "toml",
        "properties",
        "yaml",
        "yml",
        "cfg",
        "conf",
        "ini",
        "xml",
        "mcmeta",
        "png",
        "jpg",
        "jpeg",
        "webp",
        "gif",
        "bmp",
        "ogg",
        "wav",
        "mp3",
        "mp4",
        "webm",
        "zip",
        "gz",
        "7z",
    ];
    if origin == InstanceFolder::Files
        && let Some(ext) = path.extension().and_then(|ext| ext.to_str())
        && DOCUMENTS
            .iter()
            .any(|known| ext.eq_ignore_ascii_case(known))
    {
        return FileTarget::System;
    }
    FileTarget::Reveal
}

fn file(
    item: &BrowserItem,
    origin: InstanceFolder,
    checkbox: Option<AnyElement>,
    highlight: bool,
    cx: &App,
) -> Div {
    let (glyph, size, arrow) = match item.size() {
        None => (
            DesignIcon::Folder,
            tr(cx, "browser.folder").to_owned(),
            DesignIcon::ChevronRight,
        ),
        Some(bytes) => (
            file_icon(item.name()),
            byte_size(bytes),
            match file_target(item.name(), origin) {
                FileTarget::Preview => DesignIcon::ChevronRight,
                FileTarget::System => DesignIcon::ExternalLink,
                FileTarget::Reveal => DesignIcon::FolderOpen,
            },
        ),
    };
    let muted = if highlight {
        cx.theme()
            .muted_foreground
            .blend(cx.theme().foreground.opacity(0.5))
    } else {
        cx.theme().muted_foreground
    };
    h_flex()
        .h_full()
        .px_4()
        .gap_3()
        .children(checkbox)
        .child(
            Icon::new(glyph)
                .size(px(19.))
                .text_color(if item.size().is_none() {
                    cx.theme().foreground
                } else {
                    muted
                }),
        )
        .child(
            div()
                .min_w_0()
                .flex_1()
                .truncate()
                .text_sm()
                .child(item.name().to_owned()),
        )
        .child(div().w(px(86.)).text_xs().text_color(muted).child(size))
        .child(
            div()
                .w(px(124.))
                .text_xs()
                .text_color(muted)
                .child(item.modified()),
        )
        .child(Icon::new(arrow).size(px(15.)).text_color(muted))
}

fn file_icon(name: &str) -> DesignIcon {
    match name
        .rsplit('.')
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase()
        .as_str()
    {
        "jar" | "zip" | "gz" => DesignIcon::Package,
        "png" | "jpg" | "jpeg" | "webp" => DesignIcon::Image,
        "json" | "toml" | "properties" | "yaml" | "cfg" => DesignIcon::FileCode,
        _ => DesignIcon::FileText,
    }
}

#[cfg(test)]
#[path = "../../../../../../../tests/frontend/app/src/panel/instances/library/browser/file_row.rs"]
mod tests;
