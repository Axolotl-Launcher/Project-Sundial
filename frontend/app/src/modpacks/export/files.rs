// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! The second step: browse the instance and adjust single files.

use axlauncher_core::desktop::modpacks::{ExportCandidate, ExportSources, ModpackExportSnapshot};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, AnyElement, App, Button, Context, Div, Icon, IconName, ListRowKind, NoteTone,
    Scrollbar, TagKind, Window, breadcrumb, breadcrumb_item, cart_note, cart_row_name,
    cart_row_text, compact_secondary_button, div, h_flex, library, list_icon_button, px,
    quiet_checkbox, quiet_row_checkbox, search_input, tag, uniform_list, v_flex,
};

use super::ExportPage;
use super::selection::{FolderEntry, files_below, folder_entries, join, search};
use crate::byte_size::byte_size;
use crate::i18n::{interpolate, tr};
use crate::modpacks::options_list::check_state;

enum Row {
    Folder(String),
    File(usize),
}

impl ExportPage {
    pub(super) fn reset_scroll(&mut self, cx: &mut Context<'_, Self>) {
        self.list_scroll = axlauncher_ui::UniformListScrollHandle::new();
        self.scroll.set_offset(axlauncher_ui::Point::default());
        cx.notify();
    }

    pub(super) fn files_step(
        &mut self,
        snapshot: &ModpackExportSnapshot,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let query = self.search.read(cx).value().trim().to_owned();
        let rows = self.listing(snapshot, &query, cx);
        v_flex()
            .debug_selector(|| "export-files".into())
            .size_full()
            .min_h_0()
            .gap_3()
            .child(self.files_toolbar(window, cx))
            .when(query.is_empty(), |body| body.child(self.folder_path(cx)))
            .child(rows)
            .into_any_element()
    }

    fn files_toolbar(&self, window: &mut Window, cx: &mut Context<'_, Self>) -> Div {
        let selected_only = quiet_checkbox(
            "instance-export-selected-only",
            tr(cx, "instance-export.selected-only"),
            check_state(self.selected_only),
            false,
            window,
            cx,
        )
        .on_change(Self::checkbox_listener(cx, |page, selected| {
            page.selected_only = selected;
            page.list_scroll = axlauncher_ui::UniformListScrollHandle::new();
        }));
        let restore = compact_secondary_button(
            "instance-export-restore",
            !self.draft.has_manual_changes(),
            cx,
        )
        .label(tr(cx, "instance-export.restore"))
        .on_click(cx.listener(|page, _, _, cx| {
            page.draft.restore();
            page.reset_scroll(cx);
        }));
        library::tools(cx)
            .gap_3()
            .child(
                div().flex_1().min_w_0().child(
                    search_input(&self.search, false, false, cx)
                        .appearance(false)
                        .cleanable(true)
                        .aria_label(tr(cx, "instance-export.search")),
                ),
            )
            .child(selected_only)
            .child(restore)
    }

    fn folder_path(&self, cx: &mut Context<'_, Self>) -> Div {
        let mut items: Vec<Button> = vec![self.folder_item(
            0,
            tr(cx, "instance-export.root").to_owned(),
            String::new(),
            cx,
        )];
        let mut path = String::new();
        for (index, segment) in self
            .folder
            .split('/')
            .filter(|segment| !segment.is_empty())
            .enumerate()
        {
            path = join(&path, segment);
            items.push(self.folder_item(index + 1, segment.to_owned(), path.clone(), cx));
        }
        breadcrumb(items, cx)
    }

    fn folder_item(
        &self,
        index: usize,
        label: String,
        path: String,
        cx: &mut Context<'_, Self>,
    ) -> Button {
        let current = path == self.folder;
        breadcrumb_item(("instance-export-path", index), label, current, cx)
            .on_click(cx.listener(move |page, _, _, cx| page.open_folder(path.clone(), cx)))
    }

    pub(super) fn open_folder(&mut self, folder: String, cx: &mut Context<'_, Self>) {
        self.folder = folder;
        self.reset_scroll(cx);
    }

    fn listing(
        &self,
        snapshot: &ModpackExportSnapshot,
        query: &str,
        cx: &Context<'_, Self>,
    ) -> AnyElement {
        let entries: Vec<FolderEntry<'_>> = if query.is_empty() {
            folder_entries(&snapshot.files, &self.folder)
        } else {
            search(&snapshot.files, query)
                .map(FolderEntry::File)
                .collect()
        };
        let visible: Vec<_> = entries
            .into_iter()
            .filter(|entry| !self.selected_only || self.has_selection(snapshot, entry))
            .filter_map(|entry| row_index(snapshot, entry))
            .collect();
        if visible.is_empty() {
            return cart_note(
                tr(cx, "instance-export.empty-folder"),
                NoteTone::Muted,
                None,
                cx,
            )
            .into_any_element();
        }
        let searching = !query.is_empty();
        let list = uniform_list(
            "export-file-list",
            visible.len(),
            cx.processor(move |page, range: std::ops::Range<usize>, window, cx| {
                range
                    .filter_map(|idx| page.render_item(visible.get(idx)?, searching, window, cx))
                    .collect()
            }),
        )
        .track_scroll(&self.list_scroll)
        .size_full();
        div()
            .relative()
            .flex_1()
            .min_h_0()
            .w_full()
            .child(list)
            .child(
                div()
                    .absolute()
                    .right_0()
                    .top_0()
                    .bottom_0()
                    .w(Scrollbar::width())
                    .child(Scrollbar::vertical(&self.list_scroll).viewport_from_layout()),
            )
            .into_any_element()
    }

    fn render_item(
        &self,
        row: &Row,
        searching: bool,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Option<AnyElement> {
        let super::Load::Ready(snapshot) = &self.load else {
            return None;
        };
        let content = match row {
            Row::Folder(path) => {
                let name = path.rsplit('/').next()?;
                self.folder_row(snapshot, name, path.clone(), window, cx)
            }
            Row::File(index) => {
                self.file_row(snapshot.files.get(*index)?, searching, *index, window, cx)
            }
        };
        Some(
            div()
                .w_full()
                .h(px(64.))
                .pb(px(7.))
                .pr_2()
                .child(content)
                .into_any_element(),
        )
    }

    fn has_selection(&self, snapshot: &ModpackExportSnapshot, entry: &FolderEntry<'_>) -> bool {
        match entry {
            FolderEntry::Folder { path, .. } => {
                files_below(&snapshot.files, path).any(|file| self.draft.contains(file))
            }
            FolderEntry::File(file) => self.draft.contains(file),
        }
    }

    fn folder_row(
        &self,
        snapshot: &ModpackExportSnapshot,
        name: &str,
        path: String,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let tally = self.draft.tally(files_below(&snapshot.files, &path));
        let detail = interpolate(
            tr(cx, "instance-export.count"),
            &[
                ("selected", &tally.selected.to_string()),
                ("total", &tally.total.to_string()),
                ("size", &byte_size(tally.total_bytes)),
            ],
        );
        let folder = path.clone();
        let check = quiet_row_checkbox(
            format!("instance-export-folder:{path}"),
            name.to_owned(),
            tally.state(),
            false,
            window,
            cx,
        )
        .on_change(Self::checkbox_listener(cx, move |page, selected| {
            page.set_folder(&folder, selected);
        }));
        let label = interpolate(tr(cx, "instance-export.open-folder"), &[("name", name)]);
        let id = format!("instance-export-folder-row:{path}");
        let open = list_icon_button(
            format!("instance-export-open:{path}"),
            ListRowKind::Content,
            IconName::ChevronRight,
            label,
            cx,
        )
        .on_click(cx.listener(move |page, _, _, cx| page.open_folder(path.clone(), cx)));
        file_surface(id, cx)
            .items_center()
            .child(check)
            .child(Icon::new(IconName::Folder).text_color(cx.theme().muted_foreground))
            .child(cart_row_text(
                cart_row_name(name.to_owned(), cx),
                detail,
                cx,
            ))
            .child(open)
            .into_any_element()
    }

    fn set_folder(&mut self, folder: &str, selected: bool) {
        let super::Load::Ready(snapshot) = &self.load else {
            return;
        };
        let snapshot = snapshot.clone();
        self.draft
            .set_files(files_below(&snapshot.files, folder), selected);
    }

    fn file_row(
        &self,
        file: &ExportCandidate,
        full_path: bool,
        index: usize,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let name = file
            .path
            .rsplit('/')
            .next()
            .unwrap_or(&file.path)
            .to_owned();
        let detail = if full_path {
            format!("{} · {}", file.path, byte_size(file.size))
        } else {
            byte_size(file.size)
        };
        let path = file.path.clone();
        let check = quiet_row_checkbox(
            ("instance-export-file", index),
            name.clone(),
            check_state(self.draft.contains(file)),
            false,
            window,
            cx,
        )
        .on_change(Self::checkbox_listener(cx, move |page, selected| {
            page.set_file(&path, selected);
        }));
        let title = source_tags(cart_row_name(name, cx), file.sources, index, cx);
        file_surface(format!("instance-export-file-row:{}", file.path), cx)
            .items_center()
            .child(check)
            .child(Icon::new(IconName::File).text_color(cx.theme().muted_foreground))
            .child(cart_row_text(title, detail, cx))
            .into_any_element()
    }

    fn set_file(&mut self, path: &str, selected: bool) {
        let super::Load::Ready(snapshot) = &self.load else {
            return;
        };
        let snapshot = snapshot.clone();
        let file = snapshot.files.iter().filter(|file| file.path == path);
        self.draft.set_files(file, selected);
    }
}

/// Marks a file the content index already identifies on a catalog.
fn source_tags(name: Div, sources: ExportSources, index: usize, cx: &App) -> Div {
    let tags = [
        (sources.modrinth, "Modrinth", 0),
        (sources.curseforge, "CurseForge", 1),
    ];
    tags.into_iter()
        .filter(|(known, _, _)| *known)
        .fold(name, |name, (_, label, slot)| {
            name.child(tag(
                ("instance-export-source", index * 2 + slot),
                TagKind::Source,
                label,
                cx,
            ))
        })
}

fn row_index(snapshot: &ModpackExportSnapshot, entry: FolderEntry<'_>) -> Option<Row> {
    match entry {
        FolderEntry::Folder { path, .. } => Some(Row::Folder(path)),
        FolderEntry::File(file) => snapshot
            .files
            .binary_search_by(|candidate| candidate.path.cmp(&file.path))
            .ok()
            .map(Row::File),
    }
}

fn file_surface(id: String, cx: &App) -> axlauncher_ui::Stateful<Div> {
    h_flex()
        .id(id)
        .size_full()
        .gap_3()
        .px_4()
        .rounded(px(13.))
        .bg(library::surface(cx))
        .hover(|s| s.bg(axlauncher_ui::SurfaceLevels::current(cx).raised))
}
