// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::{path::Path, rc::Rc};

use axlauncher_core::desktop::content::{
    ContentEntry, ContentState, PackOwnership, Platform, ProjectRef, ResourceKind, UpdateState,
};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    Anchor, AnyElement, App, Button, ButtonVariants, CatalogMark, CheckboxState, DesignIcon,
    Disableable, Div, ElementId, InteractiveElement, IntoElement, ListColumn, ListRowKind,
    ObjectFit, QuietMenuItem, QuietSwitch, SharedString, Sizable, Window, div, h_flex, img,
    library, list_art, list_badge, list_cell, list_icon_button, list_meta, list_primary, list_row,
    list_slot_icon, list_title, px, quiet_dropdown, quiet_row_checkbox, quiet_tooltip,
};

use super::super::selection::Selection;
use crate::i18n::tr;
mod update;
use update::{update, update_button};

const KIND: ListRowKind = ListRowKind::Content;

pub(super) enum RowAction {
    Open(ProjectRef),
    Select(String, bool),
    SetEnabled(String, bool),
    Reveal(String),
    Versions(String),
    Upgrade(String),
}

pub(super) type RowHandler = dyn Fn(RowAction, &mut Window, &mut App);

/// What one content row shows and which of its controls accept input.
#[derive(Clone, Copy)]
pub(super) struct RowContext<'a> {
    pub(super) index: usize,
    pub(super) selected: &'a Selection,
    pub(super) busy: bool,
    pub(super) action: &'a Rc<RowHandler>,
}

/// Builds the rows for a visible slice; `context.index` is the slice's first index.
pub(super) fn rows<'a>(
    entries: impl Iterator<Item = &'a ContentEntry>,
    context: RowContext<'_>,
    window: &mut Window,
    cx: &mut App,
) -> Vec<AnyElement> {
    let start = context.index;
    let mut built = Vec::new();
    for (offset, entry) in entries.enumerate() {
        let context = RowContext {
            index: start + offset,
            ..context
        };
        built.push(row(entry, context, window, cx).into_any_element());
    }
    built
}

pub(super) fn row(
    entry: &ContentEntry,
    context: RowContext<'_>,
    window: &mut Window,
    cx: &mut App,
) -> impl IntoElement + use<> {
    let path = &entry.relative_path;
    let is_mod = entry.kind() == ResourceKind::Mod;
    let checkbox = is_mod.then(|| {
        row_checkbox(
            path,
            context.selected.contains(path),
            context.action.clone(),
            window,
            cx,
        )
    });
    list_row(
        ElementId::Name(format!("content-index-row:{path}").into()),
        KIND,
        context.index,
        false,
        cx,
    )
    .bg(library::surface(cx))
    .rounded(px(13.))
    .hover(|style| style.bg(axlauncher_ui::SurfaceLevels::current(cx).raised))
    .debug_selector(|| format!("content-index-row:{path}"))
    .child(list_cell(KIND, ListColumn::Select).children(checkbox))
    .child(project_art(entry.catalog_details().icon, path, cx))
    .child(primary(entry, context.action, cx))
    .when(window.viewport_size().width >= px(820.), |row| {
        row.child(source(entry, cx))
    })
    .child(version(entry, cx))
    .child(actions(entry, context.busy, context.action, cx))
}

fn row_checkbox(
    path: &str,
    checked: bool,
    action: Rc<RowHandler>,
    window: &mut Window,
    cx: &mut App,
) -> impl IntoElement + use<> {
    let state = if checked {
        CheckboxState::Checked
    } else {
        CheckboxState::Unchecked
    };
    let owned = path.to_owned();
    quiet_row_checkbox(
        ElementId::Name(format!("select:{path}").into()),
        path.to_owned(),
        state,
        false,
        window,
        cx,
    )
    .on_change(move |next, _, window, cx| {
        action(
            RowAction::Select(owned.clone(), next == CheckboxState::Checked),
            window,
            cx,
        )
    })
}

fn project_art(icon: Option<&Path>, row_path: &str, cx: &App) -> Div {
    list_art(KIND, cx)
        .rounded(px(10.))
        .children(icon.map(|icon| {
            img(icon.to_owned())
                .debug_selector(|| format!("content-index-project-icon:{row_path}"))
                .size_full()
                .object_fit(ObjectFit::Contain)
        }))
}

fn primary(entry: &ContentEntry, action: &Rc<RowHandler>, cx: &App) -> Div {
    let details = entry.catalog_details();
    let path = &entry.relative_path;
    let name = details
        .project_name
        .map_or_else(|| file_name(path).to_owned(), str::to_owned);
    let title = match details.project {
        Some(project) => {
            open_project_button(project.clone(), path, name, action.clone()).into_any_element()
        }
        None => list_title(KIND, name, !entry.enabled, cx).into_any_element(),
    };
    let title = h_flex()
        .min_w_0()
        .gap_1p5()
        .child(title)
        .when(!entry.enabled, |title| {
            title.child(list_badge(tr(cx, "content-index.disabled-badge"), cx))
        })
        .children(pack_badge(entry.pack, cx));
    let kind = kind_label(entry.kind(), cx);
    let authors = if details.authors.is_empty() {
        kind.to_owned()
    } else {
        details.authors.join(tr(cx, "discover.list-separator"))
    };
    list_primary(KIND, title).child(
        list_meta(None, authors, cx).debug_selector(move || format!("content-index-cell:{kind}")),
    )
}

fn pack_badge(ownership: PackOwnership, cx: &App) -> Option<Div> {
    let key = match ownership {
        PackOwnership::User => return None,
        PackOwnership::Pack => "content-index.pack-badge",
        PackOwnership::Modified => "content-index.pack-modified-badge",
    };
    Some(list_badge(tr(cx, key), cx))
}

fn source(entry: &ContentEntry, cx: &App) -> Div {
    let mark = match entry.state {
        ContentState::Identified(Platform::Modrinth) => Some(CatalogMark::Modrinth),
        ContentState::Identified(Platform::CurseForge) => Some(CatalogMark::CurseForge),
        _ => None,
    };
    h_flex()
        .w(axlauncher_ui::relative(0.18))
        .gap_1()
        .min_w_0()
        .children(mark.map(|mark| mark.render(cx)))
        .child(list_meta(None, entry_state(entry, cx), cx))
}

fn file_name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

fn version(entry: &ContentEntry, cx: &App) -> impl IntoElement + use<> {
    let details = entry.catalog_details();
    let path: SharedString = entry.relative_path.clone().into();
    let selector = entry.relative_path.clone();
    list_meta(
        Some(DesignIcon::Tag.into()),
        details.installed.unwrap_or("—").to_owned(),
        cx,
    )
    .w(axlauncher_ui::relative(0.16))
    .id("path")
    .debug_selector(move || format!("content-index-cell:{selector}"))
    .tooltip(move |window, cx| quiet_tooltip(path.clone(), window, cx))
}

fn actions(
    entry: &ContentEntry,
    busy: bool,
    action: &Rc<RowHandler>,
    cx: &App,
) -> impl IntoElement + use<> {
    let path = entry.relative_path.clone();
    let update = update(entry.catalog_details().update, cx);
    let switch = (entry.kind() == ResourceKind::Mod).then(|| {
        let action = action.clone();
        QuietSwitch::new(
            ElementId::Name(format!("content-enabled:{path}").into()),
            tr(cx, "content-index.enabled"),
            entry.enabled,
        )
        .hide_label()
        .neutral()
        .disabled(busy)
        .on_change(move |enabled, window, cx| {
            action(RowAction::SetEnabled(path.clone(), *enabled), window, cx)
        })
    });
    let update = match update {
        _ if entry.is_pack_locked() => lock_indicator(&entry.relative_path, cx).into_any_element(),
        Some(label) if entry.kind() == ResourceKind::Mod => {
            update_button(&entry.relative_path, label, busy, action.clone(), cx).into_any_element()
        }
        _ if matches!(
            entry.catalog_details().update,
            UpdateState::UpToDate { stale: false }
        ) =>
        {
            list_meta(None, tr(cx, "library.current"), cx).into_any_element()
        }
        _ => div().into_any_element(),
    };
    h_flex()
        .gap_3()
        .flex_shrink_0()
        .child(h_flex().w(px(100.)).justify_center().child(update))
        .children(switch)
        .child(row_menu(entry, busy, action.clone(), cx))
}

fn lock_indicator(path: &str, cx: &App) -> impl IntoElement + use<> {
    let tip: SharedString = tr(cx, "content-index.pack-locked").into();
    let id = format!("content-locked:{path}");
    div()
        .id(ElementId::Name(id.clone().into()))
        .debug_selector(move || id)
        .flex_shrink_0()
        .child(list_slot_icon(DesignIcon::Lock, cx))
        .tooltip(move |window, cx| quiet_tooltip(tip.clone(), window, cx))
}

pub(super) fn row_menu(
    entry: &ContentEntry,
    busy: bool,
    action: Rc<RowHandler>,
    cx: &App,
) -> impl IntoElement + use<> {
    let path = entry.relative_path.clone();
    let is_mod = entry.kind() == ResourceKind::Mod;
    let enabled = !entry.enabled;
    let versions = entry.catalog_details().project.is_some() && !busy && !entry.is_pack_locked();
    let trigger = list_icon_button(
        ElementId::Name(format!("content-actions:{path}").into()),
        KIND,
        DesignIcon::Ellipsis,
        tr(cx, "content-index.row-actions"),
        cx,
    )
    .debug_selector(|| format!("content-index-row-menu:{path}"));
    quiet_dropdown(trigger, Anchor::TopRight, false, move |menu, _, cx| {
        let reveal = row_menu_item(
            &path,
            &action,
            RowAction::Reveal,
            tr(cx, "content-index.reveal"),
        );
        if !is_mod {
            return menu.item(reveal);
        }
        menu.item(toggle_item(&path, &action, enabled, cx).disabled(busy))
            .item(reveal)
            .item(
                row_menu_item(
                    &path,
                    &action,
                    RowAction::Versions,
                    tr(cx, "content-index.versions"),
                )
                .disabled(!versions),
            )
    })
}

fn kind_label(kind: ResourceKind, cx: &App) -> &'static str {
    match kind {
        ResourceKind::Mod => tr(cx, "discover.kind.mod"),
        ResourceKind::ResourcePack => tr(cx, "discover.kind.resource-pack"),
        ResourceKind::ShaderPack => tr(cx, "discover.kind.shader"),
        ResourceKind::DataPack => tr(cx, "discover.kind.data-pack"),
        ResourceKind::Schematic | ResourceKind::World | ResourceKind::Screenshot => "—",
    }
}

fn toggle_item(path: &str, action: &Rc<RowHandler>, enabled: bool, cx: &App) -> QuietMenuItem {
    let (path, action) = (path.to_owned(), action.clone());
    let key = if enabled {
        "content-index.enable"
    } else {
        "content-index.disable"
    };
    QuietMenuItem::new(tr(cx, key)).on_click(move |window, cx| {
        action(RowAction::SetEnabled(path.clone(), enabled), window, cx);
    })
}

fn row_menu_item(
    path: &str,
    action: &Rc<RowHandler>,
    request: fn(String) -> RowAction,
    label: &str,
) -> QuietMenuItem {
    let (path, action) = (path.to_owned(), action.clone());
    QuietMenuItem::new(label.to_owned())
        .on_click(move |window, cx| action(request(path.clone()), window, cx))
}

fn open_project_button(
    project: ProjectRef,
    path: &str,
    name: String,
    action: Rc<RowHandler>,
) -> Button {
    Button::new(ElementId::Name(
        format!("content-index-project:{path}").into(),
    ))
    .ghost()
    .px_0()
    .font_weight(axlauncher_ui::FontWeight::SEMIBOLD)
    .small()
    .flex_shrink_1()
    .min_w_0()
    .max_w_full()
    .tooltip(name.clone())
    .label(name)
    .debug_selector(|| format!("content-index-project-name:{path}"))
    .on_click(move |_, window, cx| action(RowAction::Open(project.clone()), window, cx))
}

#[cfg(test)]
#[path = "../../../../../../../tests/frontend/app/src/panel/instances/content_index/view/rows.rs"]
mod tests;

fn entry_state(entry: &ContentEntry, cx: &App) -> &'static str {
    match entry.state {
        ContentState::Unhashed => tr(cx, "content-index.unhashed"),
        ContentState::Unresolved => tr(cx, "content-index.unresolved"),
        ContentState::Unmatched => tr(cx, "content-index.unmatched"),
        ContentState::Identified(Platform::Modrinth) => "Modrinth",
        ContentState::Identified(Platform::CurseForge) => "CurseForge",
    }
}
