// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::path::PathBuf;

use axlauncher_core::desktop::{
    bootstrap::DataRoot,
    settings::{LauncherFolders, SettingsCommandError, SettingsRequest, SettingsSnapshot},
};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    App, CheckboxState, Context, Div, Window, WindowExt, cart_caption, h_flex, page_scroll,
    primary_button, px, quiet_checkbox, secondary_button, v_flex,
};

use crate::i18n::{interpolate, tr};
use crate::panel::RootView;

const LIST_HEIGHT_RATIO: f32 = 0.5;
const ROW_HEIGHT_FACTOR: f32 = 2.25;

impl RootView {
    pub(super) fn review_launcher(
        &mut self,
        data: DataRoot,
        folders: LauncherFolders,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if folders.is_empty() {
            self.show_operation_error(tr(cx, "drop.launcher-missing"));
            return;
        }
        if self.settings_readonly() {
            self.show_operation_error(tr(cx, "instances.create.directory-unavailable"));
            return;
        }
        let groups = groups(folders, self.settings.as_ref());
        let confirm: Confirm = Box::new(cx.listener(
            move |view, selected: &LauncherFolders, window, cx| {
                view.import_launcher(&data, selected.clone(), window, cx)
            },
        ));
        let form = cx.new(|_| LauncherReview { groups, confirm });
        crate::import_dialog::open(
            "drop.launcher-title",
            window,
            cx,
            move |dialog, window, cx| {
                let viewport = window.viewport_size();
                let (body, footer) =
                    form.update(cx, |form, cx| (form.body(window, cx), form.footer(cx)));
                dialog
                    .width(px(600.).min(viewport.width - px(48.)))
                    .child(body)
                    .footer(footer)
            },
        );
    }

    fn import_launcher(
        &mut self,
        data: &DataRoot,
        folders: LauncherFolders,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if !self
            .paths
            .as_ref()
            .is_some_and(|root| root.same_content_scope(data))
        {
            self.show_operation_error(tr(cx, "content-index.instance-changed"));
            return;
        }
        let Some(client) = self
            .settings_client
            .as_ref()
            .filter(|_| !self.settings_readonly() && !self.root_editing)
        else {
            self.show_operation_error(tr(cx, "drop.launcher-failed"));
            return;
        };
        self.root_editing = true;
        self.submit_settings(
            "settings.minecraft-roots",
            client.submit(SettingsRequest::ImportMinecraftInstances(folders)),
            Self::finish_launcher_import,
            window,
            cx,
        );
        cx.notify();
    }

    fn finish_launcher_import(
        &mut self,
        result: Result<(), SettingsCommandError>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.root_editing = false;
        match result {
            Ok(()) => {
                self.show_instances(window, cx);
                self.show_operation_success(tr(cx, "drop.launcher-added").into());
            }
            Err(_) => self.show_operation_error(tr(cx, "drop.launcher-failed")),
        }
        cx.notify();
    }
}

type Confirm = Box<dyn Fn(&LauncherFolders, &mut Window, &mut App)>;

struct LauncherReview {
    confirm: Confirm,
    groups: Vec<Group>,
}

struct Group {
    path: PathBuf,
    rows: Vec<(String, Choice)>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Choice {
    Imported,
    Selected,
    Available,
}

impl Choice {
    fn initial(imported: bool) -> Self {
        if imported {
            Self::Imported
        } else {
            Self::Available
        }
    }

    fn state(self) -> CheckboxState {
        match self {
            Self::Available => CheckboxState::Unchecked,
            Self::Selected | Self::Imported => CheckboxState::Checked,
        }
    }
}

fn groups(folders: LauncherFolders, settings: Option<&SettingsSnapshot>) -> Vec<Group> {
    folders
        .into_iter()
        .map(|(path, names)| {
            let registered = settings
                .and_then(|settings| settings.minecraft_roots().find(|root| root.path() == path));
            let rows = names
                .into_iter()
                .map(|name| {
                    let state =
                        Choice::initial(registered.is_some_and(|root| root.includes(&name)));
                    (name, state)
                })
                .collect();
            Group { path, rows }
        })
        .collect()
}

impl LauncherReview {
    fn body(&self, window: &mut Window, cx: &mut Context<'_, Self>) -> Div {
        let mut list = v_flex().gap_3().pr_2();
        let mut offset = 0;
        for (index, group) in self.groups.iter().enumerate() {
            list = list.child(self.section(index, offset, window, cx));
            offset += group.rows.len();
        }
        let rows = (offset + self.groups.len()) as f32;
        let height = (window.rem_size() * ROW_HEIGHT_FACTOR * rows)
            .min(window.viewport_size().height * LIST_HEIGHT_RATIO);
        v_flex().gap_3().child(
            v_flex()
                .w_full()
                .h(height)
                .child(page_scroll("launcher-instances", list)),
        )
    }

    fn section(
        &self,
        index: usize,
        offset: usize,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Div {
        let group = &self.groups[index];
        let mut section = v_flex()
            .gap_2()
            .flex_shrink_0()
            .w_full()
            .child(self.header(index, window, cx));
        for row in 0..group.rows.len() {
            section = section.child(self.instance_row(index, row, offset, window, cx));
        }
        section
    }

    fn instance_row(
        &self,
        index: usize,
        row: usize,
        offset: usize,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Div {
        let (name, choice) = &self.groups[index].rows[row];
        let imported = *choice == Choice::Imported;
        let state = choice.state();
        let change = cx.listener(move |form, next: &CheckboxState, _, cx| {
            form.toggle(index, Some(row), *next, cx)
        });
        let checkbox = quiet_checkbox(
            ("launcher-instance", offset + row),
            name.clone(),
            state,
            imported,
            window,
            cx,
        )
        .on_change(move |next, _, window, cx| change(&next, window, cx));
        h_flex()
            .w_full()
            .pl_5()
            .gap_2()
            .child(v_flex().flex_1().min_w_0().child(checkbox))
            .when(imported, |entry| {
                entry.child(cart_caption(tr(cx, "drop.launcher-registered"), cx).flex_shrink_0())
            })
    }

    fn header(&self, index: usize, window: &mut Window, cx: &mut Context<'_, Self>) -> Div {
        let group = &self.groups[index];
        let count = |state| {
            group
                .rows
                .iter()
                .filter(|(_, choice)| *choice == state)
                .count()
        };
        let available = count(Choice::Available);
        let selected = count(Choice::Selected);
        let state = match (available, selected) {
            (0, _) => CheckboxState::Checked,
            (_, 0) => CheckboxState::Unchecked,
            _ => CheckboxState::Indeterminate,
        };
        let change = cx
            .listener(move |form, next: &CheckboxState, _, cx| form.toggle(index, None, *next, cx));
        let label = group.path.display().to_string();
        let checkbox = quiet_checkbox(
            ("launcher-group", index),
            label,
            state,
            available + selected == 0,
            window,
            cx,
        )
        .on_change(move |next, _, window, cx| change(&next, window, cx));
        h_flex()
            .w_full()
            .gap_2()
            .child(v_flex().min_w_0().flex_1().child(checkbox))
            .child(cart_caption(group.rows.len().to_string(), cx))
    }

    fn toggle(
        &mut self,
        group: usize,
        row: Option<usize>,
        next: CheckboxState,
        cx: &mut Context<'_, Self>,
    ) {
        let value = if next == CheckboxState::Checked {
            Choice::Selected
        } else {
            Choice::Available
        };
        let rows = &mut self.groups[group].rows;
        let targets = match row {
            Some(index) => std::slice::from_mut(&mut rows[index]),
            None => rows.as_mut_slice(),
        };
        for (_, choice) in targets
            .iter_mut()
            .filter(|(_, choice)| *choice != Choice::Imported)
        {
            *choice = value;
        }
        cx.refresh_windows();
    }

    fn footer(&self, cx: &Context<'_, Self>) -> Div {
        let count = self
            .groups
            .iter()
            .flat_map(|group| &group.rows)
            .filter(|(_, choice)| *choice == Choice::Selected)
            .count();
        let label = interpolate(
            tr(cx, "drop.launcher-count"),
            &[("count", &count.to_string())],
        );
        h_flex()
            .w_full()
            .gap_2()
            .child(cart_caption(label, cx).flex_1())
            .child(
                secondary_button("launcher-cancel", false, cx)
                    .label(tr(cx, "modpacks.cancel"))
                    .on_click(|_, window, cx| window.close_dialog(cx)),
            )
            .child(
                primary_button("launcher-import", count == 0, cx)
                    .label(tr(cx, "drop.start"))
                    .on_click(cx.listener(|form, _, window, cx| form.submit(window, cx))),
            )
    }

    fn submit(&self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let selected: LauncherFolders = self
            .groups
            .iter()
            .filter_map(|group| {
                let names: std::collections::BTreeSet<_> = group
                    .rows
                    .iter()
                    .filter(|(_, choice)| *choice == Choice::Selected)
                    .map(|(name, _)| name.clone())
                    .collect();
                (!names.is_empty()).then(|| (group.path.clone(), names))
            })
            .collect();
        if selected.is_empty() {
            return;
        }
        window.close_dialog(cx);
        (self.confirm)(&selected, window, cx);
    }
}
