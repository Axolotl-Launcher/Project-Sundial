// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! The third step: name the pack and choose its format.

use axlauncher_core::desktop::modpacks::{
    ModpackExportFormat, ModpackExportMetadata, ModpackExportSnapshot,
};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    AnyElement, App, Context, DesignIcon, Div, Entity, InputState, NoteTone, Window, cart_field,
    cart_note, h_flex,
    library::{self, Tone, button},
    px, text_input, v_flex,
};

use super::ExportPage;
use crate::i18n::{interpolate, tr};

const FORMATS: [ModpackExportFormat; 2] = [
    ModpackExportFormat::Modrinth,
    ModpackExportFormat::CurseForge,
];

/// The metadata fields and archive format of the written pack.
pub(super) struct PackageForm {
    pub(super) name: Entity<InputState>,
    version: Entity<InputState>,
    author: Entity<InputState>,
    summary: Entity<InputState>,
    pub(super) format: ModpackExportFormat,
}

impl PackageForm {
    pub(super) fn new<T: 'static>(
        name: &str,
        window: &mut Window,
        cx: &mut Context<'_, T>,
    ) -> Self {
        let name = cx.new(|cx| InputState::new(window, cx).default_value(name.to_owned()));
        let version = cx.new(|cx| InputState::new(window, cx).default_value("1.0.0"));
        let author = cx.new(|cx| InputState::new(window, cx));
        let summary = cx.new(|cx| InputState::new(window, cx));
        for input in [&name, &version] {
            cx.observe(input, |_, _, cx| cx.notify()).detach();
        }
        Self {
            name,
            version,
            author,
            summary,
            format: ModpackExportFormat::Modrinth,
        }
    }

    pub(super) fn is_complete(&self, cx: &App) -> bool {
        !self.name.read(cx).value().trim().is_empty()
            && !self.version.read(cx).value().trim().is_empty()
    }

    pub(super) fn metadata(&self, cx: &App) -> ModpackExportMetadata {
        let optional = |input: &Entity<InputState>| {
            let value = input.read(cx).value().trim().to_owned();
            (!value.is_empty()).then_some(value)
        };
        ModpackExportMetadata {
            name: self.name.read(cx).value().trim().to_owned(),
            version: self.version.read(cx).value().trim().to_owned(),
            summary: optional(&self.summary),
            author: optional(&self.author),
        }
    }
}

impl ExportPage {
    pub(super) fn package_step(
        &mut self,
        snapshot: &ModpackExportSnapshot,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let form = &self.package;
        let field = |key: &'static str, input: &Entity<InputState>, cx: &App| {
            cart_field(
                tr(cx, key),
                text_input(input, false, cx).aria_label(tr(cx, key)),
                cx,
            )
        };
        let metadata = library::settings_group(
            tr(cx, "instance-export.step-package"),
            DesignIcon::Package,
            cx,
        )
        .child(
            h_flex()
                .gap_3()
                .items_end()
                .w_full()
                .child(
                    field("instance-export.name", &form.name, cx)
                        .flex_1()
                        .min_w_0(),
                )
                .child(field("instance-export.version", &form.version, cx).w_40()),
        )
        .child(field("instance-export.author", &form.author, cx))
        .child(field("instance-export.summary", &form.summary, cx));
        let format =
            library::settings_group(tr(cx, "instance-export.format"), DesignIcon::Files, cx)
                .child(self.format_field(cx))
                .child(self.source_summary(snapshot, cx))
                .children(self.package_notes(snapshot, cx));
        v_flex()
            .gap_3()
            .flex_shrink_0()
            .w_full()
            .child(metadata)
            .child(format)
            .into_any_element()
    }

    /// How many selected files the chosen format can reference instead of storing.
    fn source_summary(&self, snapshot: &ModpackExportSnapshot, cx: &Context<'_, Self>) -> Div {
        let selected = snapshot
            .files
            .iter()
            .filter(|file| self.draft.contains(file));
        let (referenced, bundled) =
            selected.fold((0usize, 0usize), |(referenced, bundled), file| {
                let known = match self.package.format {
                    ModpackExportFormat::Modrinth => file.sources.modrinth,
                    ModpackExportFormat::CurseForge => file.sources.curseforge,
                };
                (
                    referenced + usize::from(known),
                    bundled + usize::from(!known),
                )
            });
        let catalog = match self.package.format {
            ModpackExportFormat::Modrinth => "Modrinth",
            ModpackExportFormat::CurseForge => "CurseForge",
        };
        let text = interpolate(
            tr(cx, "instance-export.sources"),
            &[
                ("referenced", &referenced.to_string()),
                ("catalog", catalog),
                ("bundled", &bundled.to_string()),
            ],
        );
        cart_note(text, NoteTone::Accent, None, cx)
    }

    fn package_notes(&self, snapshot: &ModpackExportSnapshot, cx: &Context<'_, Self>) -> Vec<Div> {
        self.refresh_notice
            .as_ref()
            .and_then(|notice| notice.text(self.package.format, cx))
            .into_iter()
            .chain(snapshot.warnings.iter().cloned())
            .map(|note| cart_note(note, NoteTone::Danger, None, cx))
            .collect()
    }

    fn format_field(&self, cx: &Context<'_, Self>) -> Div {
        let mut row = h_flex().gap_2().w_full();
        for format in FORMATS {
            let key = format_key(format);
            let selected = self.package.format == format;
            let tone = format_tone(selected);
            row = row.child(
                button(key, tone, cx)
                    .flex_1()
                    .h(px(42.))
                    .toggled(selected)
                    .label(tr(cx, key))
                    .debug_selector(move || key.into())
                    .on_click(cx.listener(move |page, _, _, cx| page.select_format(format, cx))),
            );
        }
        row
    }

    fn select_format(&mut self, format: ModpackExportFormat, cx: &mut Context<'_, Self>) {
        self.package.format = format;
        cx.notify();
    }
}
fn format_tone(selected: bool) -> Tone {
    if selected { Tone::Strong } else { Tone::Subtle }
}

fn format_key(format: ModpackExportFormat) -> &'static str {
    match format {
        ModpackExportFormat::Modrinth => "instance-export.format-modrinth",
        ModpackExportFormat::CurseForge => "instance-export.format-curseforge",
    }
}
