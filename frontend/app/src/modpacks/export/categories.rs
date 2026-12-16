// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! The first step: choose whole categories, packs and worlds.

use std::ops::Range;

use axlauncher_core::desktop::modpacks::{ExportCategory, ModpackExportSnapshot};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, AnyElement, App, CheckboxState, Context, DesignIcon, Div, Icon, NoteTone, Window,
    cart_note, cart_row_name, cart_row_text, div, h_flex, library, px, quiet_row_checkbox, rems,
    v_flex,
};

use super::ExportPage;
use crate::byte_size::byte_size;
use crate::i18n::{interpolate, tr};

/// Indents the packs and worlds below their category.
const ENTRY_INDENT: axlauncher_ui::Rems = rems(2.);

impl ExportPage {
    pub(super) fn categories_step(
        &mut self,
        snapshot: &ModpackExportSnapshot,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let mut rows = Vec::new();
        for range in category_ranges(snapshot) {
            let first = rows.len();
            rows.extend(self.category_rows(snapshot, range, first, window, cx));
        }
        v_flex()
            .debug_selector(|| "export-categories".into())
            .gap_3()
            .flex_shrink_0()
            .child(self.requirements_card(cx))
            .children(empty_note(snapshot, cx))
            .child(v_flex().gap_2().children(rows))
            .children(protected_note(snapshot, cx))
            .into_any_element()
    }

    fn requirements_card(&self, cx: &Context<'_, Self>) -> Div {
        h_flex()
            .w_full()
            .gap_3()
            .rounded(px(14.))
            .p_3()
            .bg(library::surface(cx))
            .child(
                Icon::new(DesignIcon::Box)
                    .size(px(20.))
                    .text_color(cx.theme().muted_foreground),
            )
            .child(cart_row_name(self.requirements.clone(), cx))
    }

    fn category_rows(
        &self,
        snapshot: &ModpackExportSnapshot,
        groups: Range<usize>,
        first: usize,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Vec<AnyElement> {
        let Some(category) = snapshot
            .groups
            .get(groups.start)
            .map(|group| group.category)
        else {
            return Vec::new();
        };
        let mut rows = vec![GroupRow {
            groups: groups.clone(),
            label: tr(cx, category_key(category)).to_owned(),
            nested: false,
            icon: category_icon(category),
            index: first,
        }];
        if category.splits_by_entry() {
            rows.extend(groups.enumerate().map(|(position, group)| GroupRow {
                groups: group..group + 1,
                label: entry_name(snapshot, group),
                nested: true,
                icon: DesignIcon::Folder,
                index: first + 1 + position,
            }));
        }
        rows.into_iter()
            .map(|row| self.group_row(snapshot, row, window, cx))
            .collect()
    }

    fn group_row(
        &self,
        snapshot: &ModpackExportSnapshot,
        row: GroupRow,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let groups = row.groups;
        let files = snapshot
            .files
            .iter()
            .filter(|file| groups.contains(&file.group));
        let tally = self.draft.tally(files);
        let selected = groups
            .clone()
            .filter(|group| self.draft.has_group(*group))
            .count();
        let state = match selected {
            0 => CheckboxState::Unchecked,
            count if count == groups.len() => CheckboxState::Checked,
            _ => CheckboxState::Indeterminate,
        };
        let detail = interpolate(
            tr(cx, "instance-export.count"),
            &[
                ("selected", &tally.selected.to_string()),
                ("total", &tally.total.to_string()),
                ("size", &byte_size(tally.total_bytes)),
            ],
        );
        let check = quiet_row_checkbox(
            ("instance-export-group", row.index),
            row.label.clone(),
            state,
            false,
            window,
            cx,
        )
        .on_change(Self::checkbox_listener(cx, move |page, selected| {
            page.draft.set_groups(groups.clone(), selected);
        }));
        h_flex()
            .id(("instance-export-group-row", row.index))
            .flex_shrink_0()
            .gap_3()
            .rounded(px(13.))
            .bg(library::surface(cx))
            .px_4()
            .h(px(58.))
            .when(row.nested, |line| line.ml(ENTRY_INDENT).h(px(50.)))
            .hover(|s| s.bg(axlauncher_ui::SurfaceLevels::current(cx).raised))
            .child(check)
            .child(
                Icon::new(row.icon)
                    .size(px(18.))
                    .text_color(cx.theme().muted_foreground),
            )
            .child(cart_row_text(cart_row_name(row.label, cx), detail, cx))
            .into_any_element()
    }

    pub(super) fn selection_summary(
        &self,
        snapshot: &ModpackExportSnapshot,
        cx: &Context<'_, Self>,
    ) -> Div {
        let tally = self.draft.tally(&snapshot.files);
        let text = interpolate(
            tr(cx, "instance-export.selection"),
            &[
                ("count", &tally.selected.to_string()),
                ("size", &byte_size(tally.bytes)),
            ],
        );
        div()
            .min_w_0()
            .ml_2()
            .text_sm()
            .text_color(cx.theme().muted_foreground)
            .truncate()
            .child(text)
    }
}

/// One category, pack or world row of the first step.
struct GroupRow {
    groups: Range<usize>,
    label: String,
    nested: bool,
    icon: DesignIcon,
    /// The row's position in the whole list, for its stable ID and fill.
    index: usize,
}

/// The pack or world folder name a nested row shows.
fn entry_name(snapshot: &ModpackExportSnapshot, group: usize) -> String {
    let entry = snapshot
        .groups
        .get(group)
        .and_then(|group| group.entry.as_deref())
        .unwrap_or_default();
    entry
        .split_once('/')
        .map_or(entry, |(_, name)| name)
        .to_owned()
}

/// Consecutive groups of one category, in snapshot order.
fn category_ranges(snapshot: &ModpackExportSnapshot) -> Vec<Range<usize>> {
    let mut ranges: Vec<Range<usize>> = Vec::new();
    for (index, group) in snapshot.groups.iter().enumerate() {
        let continues = ranges.last().is_some_and(|range| {
            snapshot
                .groups
                .get(range.start)
                .is_some_and(|first| first.category == group.category)
        });
        match ranges.last_mut() {
            Some(range) if continues => range.end = index + 1,
            _ => ranges.push(index..index + 1),
        }
    }
    ranges
}

fn empty_note(snapshot: &ModpackExportSnapshot, cx: &App) -> Option<Div> {
    snapshot.files.is_empty().then(|| {
        cart_note(
            tr(cx, "instance-export.no-files"),
            NoteTone::Muted,
            None,
            cx,
        )
    })
}

fn protected_note(snapshot: &ModpackExportSnapshot, cx: &App) -> Option<Div> {
    (snapshot.protected > 0).then(|| {
        let text = interpolate(
            tr(cx, "instance-export.protected"),
            &[("count", &snapshot.protected.to_string())],
        );
        cart_note(text, NoteTone::Muted, None, cx)
    })
}

pub(super) fn category_key(category: ExportCategory) -> &'static str {
    match category {
        ExportCategory::GameSettings => "instance-export.category-game-settings",
        ExportCategory::PersonalRecords => "instance-export.category-personal-records",
        ExportCategory::OptiFine => "instance-export.category-optifine",
        ExportCategory::OldResources => "instance-export.category-old-resources",
        ExportCategory::MapRecords => "instance-export.category-map-records",
        ExportCategory::JeiRecords => "instance-export.category-jei-records",
        ExportCategory::EmiRecords => "instance-export.category-emi-records",
        ExportCategory::PatchouliRecords => "instance-export.category-patchouli-records",
        ExportCategory::Mods => "instance-export.category-mods",
        ExportCategory::ModConfig => "instance-export.category-mod-config",
        ExportCategory::DefaultConfig => "instance-export.category-default-config",
        ExportCategory::ImportantData => "instance-export.category-important-data",
        ExportCategory::ResourcePacks => "instance-export.category-resource-packs",
        ExportCategory::ShaderPacks => "instance-export.category-shader-packs",
        ExportCategory::Worlds => "instance-export.category-worlds",
        ExportCategory::Screenshots => "instance-export.category-screenshots",
        ExportCategory::Schematics => "instance-export.category-schematics",
        ExportCategory::Recordings => "instance-export.category-recordings",
        ExportCategory::Servers => "instance-export.category-servers",
        ExportCategory::Other => "instance-export.category-other",
    }
}

fn category_icon(category: ExportCategory) -> DesignIcon {
    use ExportCategory::*;
    match category {
        Mods => DesignIcon::Puzzle,
        Worlds => DesignIcon::Globe,
        Servers => DesignIcon::Server,
        Screenshots | ResourcePacks | ShaderPacks => DesignIcon::Image,
        GameSettings | ModConfig | DefaultConfig | OptiFine => DesignIcon::Settings,
        MapRecords => DesignIcon::MapPin,
        _ => DesignIcon::Files,
    }
}
