// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::{Batch, LocalInstall, ResourceKind, Review, Selection, Target};
use crate::ui_scheduler::ui_scheduler;
use crate::{i18n::tr, project_content::kind_label};
use axlauncher_core::desktop::{bootstrap::DataRoot, content::DesktopContent};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    Anchor, AnyElement, App, Context, Div, ElementId, NoteTone, QuietMenuItem, Window,
    cart_field_trigger, h_flex, quiet_dropdown,
};
use axlauncher_ui::{WindowExt, cart_field, cart_note, primary_button, secondary_button, v_flex};

impl Review {
    pub(super) fn new(
        data: DataRoot,
        batch: Batch,
        targets: Vec<Target>,
        service: DesktopContent,
        inspector: axlauncher_core::desktop::modpacks::ModpackClient,
        cx: &mut Context<'_, Self>,
    ) -> Self {
        let target = targets
            .iter()
            .position(|choice| choice.selected)
            .or_else(|| (targets.len() == 1).then_some(0));
        Self {
            data,
            batch,
            targets,
            target,
            worlds: Vec::new(),
            world: None,
            status: None,
            service,
            inspector,
            inspecting: false,
            ui: ui_scheduler(cx),
        }
    }

    fn selection(&self) -> Option<Selection<'_>> {
        if !self.can_import() {
            return None;
        }
        Some(Selection {
            data: &self.data,
            target: self.selected(),
            service: &self.service,
            items: self.items(),
            packs: self
                .batch
                .packs
                .iter()
                .map(|(_, pack)| pack.clone())
                .collect(),
        })
    }

    fn items(&self) -> Vec<LocalInstall> {
        let world = self.world.and_then(|index| self.worlds.get(index));
        self.batch
            .resources
            .iter()
            .filter_map(|row| row.install(world))
            .collect()
    }

    fn confirm(
        &self,
        confirm: &impl Fn(Selection<'_>, &mut Window, &mut App),
        window: &mut Window,
        cx: &mut App,
    ) {
        if let Some(selection) = self.selection() {
            window.close_dialog(cx);
            confirm(selection, window, cx);
        }
    }

    pub(super) fn needs_world(&self) -> bool {
        self.batch
            .resources
            .iter()
            .any(|row| row.kind == Some(ResourceKind::DataPack))
    }

    fn can_import(&self) -> bool {
        if self.inspecting {
            return false;
        }
        if self.batch.resources.is_empty() {
            return !self.batch.packs.is_empty();
        }
        if self.target.is_none() || self.batch.resources.iter().any(|row| row.kind.is_none()) {
            return false;
        }
        if self.needs_world() && self.world.is_none() {
            return self.status == Some("content-cart.no-worlds")
                && (!self.batch.packs.is_empty()
                    || self
                        .batch
                        .resources
                        .iter()
                        .any(|row| row.kind != Some(ResourceKind::DataPack)));
        }
        true
    }
}

fn picker<T: 'static>(
    id: impl Into<ElementId>,
    label: String,
    selected: Option<usize>,
    choices: Vec<String>,
    choose: impl Fn(&mut T, usize, &mut Window, &mut Context<'_, T>) + Copy + 'static,
    cx: &Context<'_, T>,
) -> AnyElement {
    let trigger = cart_field_trigger(id, label, None, false, cx);
    let view = cx.entity().downgrade();
    let select = move |index, window: &mut Window, cx: &mut App| {
        if let Some(form) = view.upgrade() {
            form.update(cx, |form, cx| choose(form, index, window, cx));
            cx.refresh_windows();
        }
    };
    quiet_dropdown(trigger, Anchor::TopLeft, false, move |mut menu, _, _| {
        for (index, label) in choices.iter().enumerate() {
            let select = select.clone();
            menu = menu.item(
                QuietMenuItem::new(label.clone())
                    .checked(selected == Some(index))
                    .on_click(move |window, cx| select(index, window, cx)),
            );
        }
        menu
    })
}

impl Review {
    pub(super) fn body(&self, cx: &Context<'_, Self>) -> Div {
        let label = self.selected().map_or_else(
            || tr(cx, "home.choose-instance").to_owned(),
            |target| target.label.clone(),
        );
        let picker = self::picker(
            "drop-target",
            label,
            self.target,
            self.targets
                .iter()
                .map(|target| format!("{} · {}", target.label, target.detail))
                .collect(),
            |form, index, window, cx| {
                form.target = Some(index);
                form.load_worlds(window, cx);
            },
            cx,
        );
        let mut body = v_flex().gap_3().pb_3().flex_none().w_full();
        if !self.batch.resources.is_empty() {
            body = body
                .child(super::tray::group(
                    "drop.existing",
                    self.batch.resources.len(),
                    cx,
                ))
                .child(picker);
        }
        if self.needs_world() && self.target.is_some() {
            body = body.child(self.world_field(cx));
        }
        let resources = self
            .batch
            .resources
            .iter()
            .enumerate()
            .map(|(index, row)| (index, self.resource(index, row, cx)));
        let groups = self.groups(resources, cx);
        body.child(groups)
            .child(cart_note(tr(cx, "drop.note"), NoteTone::Muted, None, cx))
    }

    fn world_field(&self, cx: &Context<'_, Self>) -> AnyElement {
        if let Some(key) = self.status {
            cart_note(tr(cx, key), NoteTone::Muted, None, cx).into_any_element()
        } else {
            let label = self
                .world
                .and_then(|index| self.worlds.get(index))
                .cloned()
                .unwrap_or_else(|| tr(cx, "drop.choose-world").to_owned());
            let picker = self::picker(
                "drop-world",
                label,
                self.world,
                self.worlds.clone(),
                |form, index, _, _| form.world = Some(index),
                cx,
            );
            cart_field(tr(cx, "content-cart.world"), picker, cx).into_any_element()
        }
    }

    fn resource(&self, index: usize, row: &super::Row, cx: &Context<'_, Self>) -> Div {
        if let Some(kind) = row.archive.unambiguous_kind() {
            return self.resource_row(&row.name, kind, cx);
        }
        let selected = row
            .archive
            .choices()
            .position(|kind| Some(kind) == row.kind);
        let label = row
            .kind
            .map_or_else(|| tr(cx, "drop.choose-kind"), |kind| kind_label(kind, cx));
        let choices = row
            .archive
            .choices()
            .map(|kind| kind_label(kind, cx).to_owned())
            .collect();
        let picker = self::picker(
            ("drop-kind", index),
            label.to_owned(),
            selected,
            choices,
            move |form, choice, window, cx| {
                let row = &mut form.batch.resources[index];
                row.kind = row.archive.choices().nth(choice);
                form.load_worlds(window, cx);
            },
            cx,
        );
        cart_field(row.name.clone(), picker, cx)
    }

    pub(super) fn footer(
        &self,
        cx: &Context<'_, Self>,
        confirm: impl Fn(Selection<'_>, &mut Window, &mut App) + 'static,
    ) -> Div {
        let cancel = secondary_button("drop-cancel", false, cx)
            .label(tr(cx, "modpacks.cancel"))
            .on_click(|_, window, cx| window.close_dialog(cx));
        let disabled = !self.can_import();
        let submit = primary_button("drop-import", disabled, cx)
            .label(tr(cx, "drop.start"))
            .on_click(cx.listener(move |form, _, window, cx| {
                form.confirm(&confirm, window, cx);
            }));
        h_flex()
            .w_full()
            .justify_end()
            .gap_2()
            .child(cancel)
            .child(submit)
    }
}
