// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Instance settings keep the heap draft alive until it is saved or discarded.

use super::{MemoryEditor, MemorySave, Target};
use crate::i18n::{interpolate, tr};
use axlauncher_core::desktop::settings::{MaximumHeap, MemoryAllocation, SettingsSnapshot};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, App, ConfirmationKind, Context, DesignIcon, Disableable, Div, Entity, Icon, Label,
    NotificationType, QuietTabs, Window, WindowExt, div, h_flex,
    library::{self, Tone, button},
    open_quiet_confirmation, quiet_toast,
};

impl MemoryEditor {
    pub(in crate::panel) fn instance(
        saved: Option<MaximumHeap>,
        settings: Option<&SettingsSnapshot>,
        window: &mut Window,
        cx: &mut App,
        commit: impl Fn(
            Option<MaximumHeap>,
            Option<MaximumHeap>,
            &mut App,
        ) -> Result<MemorySave, String>
        + 'static,
    ) -> Entity<Self> {
        let target = Target::Instance {
            global: settings.map(SettingsSnapshot::memory),
            readonly: settings.is_none_or(SettingsSnapshot::is_read_only),
        };
        cx.new(|cx| {
            Self::new(
                target,
                saved,
                settings.map_or(0, SettingsSnapshot::physical_memory_mib),
                Box::new(move |expected, heap, _, cx| commit(expected, heap, cx)),
                window,
                cx,
            )
        })
    }

    pub(in crate::panel) fn sync_instance(
        &mut self,
        current: Option<MemoryAllocation>,
        locked: bool,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let Target::Instance { global, readonly } = &mut self.target else {
            return;
        };
        if *global == current && *readonly == locked {
            return;
        }
        let refresh_default = *global != current && !self.manual && self.saved.is_none();
        *global = current;
        *readonly = locked;
        if refresh_default && self.pending.is_none() {
            self.reset(window, cx);
        } else {
            cx.notify();
        }
    }

    pub(in crate::panel) fn saving(&self) -> bool {
        self.pending.is_some()
    }

    pub(super) fn dirty(&self, cx: &App) -> bool {
        self.manual != self.saved.is_some() || (self.manual && self.heap(cx) != self.saved)
    }

    pub(in crate::panel) fn has_changes(&self, cx: &App) -> bool {
        self.pending.is_some() || self.dirty(cx)
    }

    pub(in crate::panel) fn allow_close(
        editor: &Entity<Self>,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        let state = editor.read(cx);
        if state.pending.is_some() {
            return false;
        }
        if !state.dirty(cx) {
            return true;
        }
        confirm_discard(window, cx, |window, cx| window.close_dialog(cx));
        false
    }

    pub(super) fn reset(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.manual = self.saved.is_some();
        self.error = None;
        let mib = self.target.initial(self.saved).mib().min(self.limit_mib);
        self.input
            .update(cx, |input, cx| input.set_value(mib.to_string(), window, cx));
        self.slider
            .update(cx, |slider, cx| slider.set_value(mib as f32, window, cx));
        cx.notify();
    }

    fn saved_label(&self, global: Option<MemoryAllocation>, cx: &App) -> String {
        let (key, value) = match self.saved {
            Some(heap) => ("instances.memory.overridden", format!("{} MiB", heap.mib())),
            None => ("instances.memory.inherited", global_value(global, cx)),
        };
        interpolate(tr(cx, key), &[("value", &value)])
    }

    pub(super) fn notify_saved(&self, window: &mut Window, cx: &mut App) {
        if let Target::Instance { global, .. } = self.target {
            window.push_notification(
                quiet_toast(NotificationType::Success, self.saved_label(global, cx), cx),
                cx,
            );
        }
    }

    pub(super) fn instance_group(
        &self,
        global: Option<MemoryAllocation>,
        readonly: bool,
        invalid: bool,
        cx: &Context<'_, Self>,
    ) -> Div {
        let tabs = QuietTabs::segmented("instance-heap-mode")
            .tab(None, tr(cx, "instances.memory.inherit"))
            .tab(None, tr(cx, "instances.memory.manual"))
            .selected_index(usize::from(self.manual))
            .when(!self.blocked(), |tabs| {
                tabs.on_change(cx.listener(Self::set_mode))
            });
        library::settings_group_with_actions(
            tr(cx, "settings.memory.title"),
            DesignIcon::MemoryStick,
            Some(
                div()
                    .when(self.blocked(), |el| el.opacity(0.55))
                    .child(tabs),
            ),
            cx,
        )
        .gap_3()
        .when(self.manual, |group| group.child(self.render_maximum(cx)))
        .child(self.hint(global, invalid, cx))
        .child(self.footer(global, readonly, invalid, cx))
    }

    fn hint(&self, global: Option<MemoryAllocation>, invalid: bool, cx: &App) -> Div {
        let key = if self.manual {
            "instances.memory.override-hint"
        } else {
            "instances.memory.inherit-hint"
        };
        let (icon, color, message) = if invalid {
            (
                DesignIcon::CircleAlert,
                cx.theme().danger,
                self.range_error(cx),
            )
        } else if let Some(error) = &self.error {
            (
                DesignIcon::CircleAlert,
                cx.theme().danger,
                interpolate(tr(cx, "instances.memory.failed"), &[("error", error)]),
            )
        } else {
            (
                DesignIcon::Info,
                cx.theme().muted_foreground,
                interpolate(tr(cx, key), &[("value", &global_value(global, cx))]),
            )
        };
        h_flex()
            .gap_2()
            .text_xs()
            .text_color(color)
            .child(Icon::new(icon).size_4())
            .child(
                Label::new(message)
                    .id("instance-memory-hint")
                    .text_color(color)
                    .flex_1()
                    .min_w_0(),
            )
    }

    fn cancel_clicked(
        &mut self,
        _: &axlauncher_ui::ClickEvent,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let editor = cx.entity();
        confirm_discard(window, cx, move |window, cx| {
            editor.update(cx, |editor, cx| editor.reset(window, cx))
        });
    }

    fn footer(
        &self,
        global: Option<MemoryAllocation>,
        readonly: bool,
        invalid: bool,
        cx: &Context<'_, Self>,
    ) -> Div {
        let dirty = self.dirty(cx);
        let status = if global.is_none() {
            Some(tr(cx, "settings.memory.unavailable").to_owned())
        } else if readonly {
            Some(tr(cx, "instances.memory.readonly").to_owned())
        } else if self.pending.is_some() {
            Some(tr(cx, "instances.memory.saving").to_owned())
        } else if dirty {
            Some(tr(cx, "instances.memory.unsaved").to_owned())
        } else {
            self.manual.then(|| self.saved_label(global, cx))
        };
        let save = if self.error.is_some() {
            "instances.memory.retry"
        } else {
            "settings.memory.editor.save"
        };
        h_flex()
            .border_t_1()
            .border_color(cx.theme().border)
            .pt_3()
            .gap_2()
            .justify_end()
            .children(status.map(|status| {
                Label::new(status)
                    .id("instance-memory-status")
                    .min_w_0()
                    .flex_1()
                    .text_xs()
                    .text_color(if dirty {
                        cx.theme().primary
                    } else {
                        cx.theme().muted_foreground
                    })
            }))
            .when(dirty, |row| {
                row.child(
                    button("cancel-memory", Tone::Plain, cx)
                        .label(tr(cx, "settings.memory.editor.cancel"))
                        .debug_selector(|| "cancel-memory".into())
                        .disabled(self.blocked())
                        .on_click(cx.listener(Self::cancel_clicked)),
                )
            })
            .child(
                button("save-memory", Tone::Primary, cx)
                    .debug_selector(|| "save-memory".into())
                    .label(tr(cx, save))
                    .disabled(self.blocked() || invalid || !dirty)
                    .on_click(cx.listener(Self::save_clicked)),
            )
    }
}

fn global_value(global: Option<MemoryAllocation>, cx: &App) -> String {
    match global {
        Some(MemoryAllocation::Manual(heap)) => format!("{} MiB", heap.mib()),
        _ => super::super::global_label(global, cx),
    }
}

fn confirm_discard(
    window: &mut Window,
    cx: &mut App,
    discard: impl Fn(&mut Window, &mut App) + 'static,
) {
    open_quiet_confirmation(
        window,
        cx,
        ConfirmationKind::Standard,
        tr(cx, "instances.memory.discard-title"),
        tr(cx, "instances.memory.discard-body"),
        (
            tr(cx, "instances.memory.keep"),
            tr(cx, "instances.memory.discard"),
        ),
        discard,
    );
}
