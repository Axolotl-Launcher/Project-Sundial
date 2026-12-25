// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! The heap form used in global and instance settings.

use axlauncher_core::desktop::settings::{MaximumHeap, MemoryAllocation};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, App, AsyncWindowContext, Button, ButtonVariants, ClickEvent, Context,
    DialogEntrance, Disableable, Entity, InputEvent, InputState, IntoElement, Label, NumberInput,
    RadioGroup, Render, Slider, SliderEvent, SliderState, WeakEntity, Window, WindowExt, h_flex,
    v_flex,
};

use crate::i18n::{interpolate, tr};
use crate::panel::memory_edits::{MemoryCancel, MemorySave};

mod inline;

type Commit = dyn Fn(
    Option<MaximumHeap>,
    Option<MaximumHeap>,
    &mut Window,
    &mut App,
) -> Result<MemorySave, String>;

#[derive(Clone, Copy)]
enum Target {
    Global,
    Instance {
        global: Option<MemoryAllocation>,
        readonly: bool,
    },
}

pub(super) fn open(
    saved: Option<MaximumHeap>,
    physical_memory_mib: u32,
    window: &mut Window,
    cx: &mut App,
    commit: impl Fn(Option<MaximumHeap>, &mut Window, &mut App) -> Result<MemorySave, String> + 'static,
) {
    let editor = cx.new(|cx| {
        MemoryEditor::new(
            Target::Global,
            saved,
            physical_memory_mib,
            Box::new(move |_, heap, window, cx| commit(heap, window, cx)),
            window,
            cx,
        )
    });
    window.open_dialog(cx, move |dialog, _, cx| {
        let confirm = editor.clone();
        let dismiss = editor.clone();
        dialog
            .entrance(DialogEntrance::FadeSlide)
            .title(tr(cx, "settings.memory.title"))
            .overlay_closable(false)
            .on_ok(move |_, window, cx| {
                confirm.update(cx, |editor, cx| editor.submit(window, cx));
                false
            })
            .on_close(move |_, _, cx| dismiss.update(cx, |editor, _| editor.dismiss()))
            .child(editor.clone())
    });
}

pub(in crate::panel) struct MemoryEditor {
    commit: Box<Commit>,
    target: Target,
    saved: Option<MaximumHeap>,
    manual: bool,
    limit_mib: u32,
    input: Entity<InputState>,
    slider: Entity<SliderState>,
    error: Option<String>,
    pending: Option<MemoryCancel>,
    dismissed: bool,
}

impl MemoryEditor {
    fn new(
        target: Target,
        saved: Option<MaximumHeap>,
        physical_memory_mib: u32,
        commit: Box<Commit>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Self {
        let mib = target.initial(saved).mib();
        let limit_mib = physical_memory_mib
            .max(mib)
            .max(MaximumHeap::MINIMUM_MIB + 1);
        let input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(mib.to_string())
                .validate(|value, _| value.bytes().all(|byte| byte.is_ascii_digit()))
        });
        let slider = cx.new(|_| {
            SliderState::new()
                .min(MaximumHeap::MINIMUM_MIB as f32)
                .max(limit_mib as f32)
                .default_value(mib as f32)
        });
        cx.subscribe_in(&input, window, Self::input_changed)
            .detach();
        cx.subscribe_in(&slider, window, Self::slider_changed)
            .detach();
        Self {
            commit,
            target,
            saved,
            manual: saved.is_some(),
            limit_mib,
            input,
            slider,
            error: None,
            pending: None,
            dismissed: false,
        }
    }

    fn heap(&self, cx: &App) -> Option<MaximumHeap> {
        let mib: u32 = self.input.read(cx).value().parse().ok()?;
        (mib <= self.limit_mib).then_some(())?;
        MaximumHeap::new(mib)
    }

    fn save_clicked(&mut self, _: &ClickEvent, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.submit(window, cx);
    }

    fn submit(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if self.blocked() || self.dismissed || (self.inline() && !self.dirty(cx)) {
            return;
        }
        let heap = self.manual.then(|| self.heap(cx)).flatten();
        if self.manual && heap.is_none() {
            return;
        }
        self.error = None;
        let (task, cancel) = match (self.commit)(self.saved, heap, window, cx) {
            Ok(save) => save,
            Err(error) => {
                self.error = Some(error);
                cx.notify();
                return;
            }
        };
        self.pending = Some(cancel);
        cx.spawn_in(window, async move |editor, cx| {
            Self::complete_save(editor, cx, heap, task.await);
        })
        .detach();
        cx.notify();
    }

    fn complete_save(
        editor: WeakEntity<Self>,
        cx: &mut AsyncWindowContext,
        heap: Option<MaximumHeap>,
        result: Result<(), String>,
    ) {
        if let Err(error) = editor.update_in(cx, |editor, window, cx| {
            editor.finished(heap, result, window, cx);
        }) {
            tracing::debug!(%error, "Memory editor closed during save");
        }
    }

    fn finished(
        &mut self,
        heap: Option<MaximumHeap>,
        result: Result<(), String>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.pending = None;
        if self.dismissed {
            return;
        }
        match result {
            Ok(()) if self.inline() => {
                self.saved = heap;
                self.reset(window, cx);
                self.notify_saved(window, cx);
            }
            Ok(()) => window.close_dialog(cx),
            Err(error) => {
                self.error = Some(error);
                cx.notify();
            }
        }
    }

    fn dismiss(&mut self) {
        self.dismissed = true;
        if let Some(cancel) = &self.pending {
            cancel();
        }
    }

    fn set_mode(&mut self, index: &usize, _: &mut Window, cx: &mut Context<'_, Self>) {
        if self.blocked() {
            return;
        }
        self.manual = *index == 1;
        self.error = None;
        cx.notify();
    }

    fn inline(&self) -> bool {
        matches!(self.target, Target::Instance { .. })
    }

    fn blocked(&self) -> bool {
        self.pending.is_some() || matches!(self.target, Target::Instance { readonly: true, .. })
    }

    fn render_maximum(&self, cx: &App) -> impl IntoElement + use<> {
        let scale = v_flex()
            .min_w_0()
            .flex_1()
            .gap_1()
            .child(
                Slider::new(&self.slider)
                    .disabled(self.blocked())
                    .accessibility_label(tr(cx, "settings.memory.editor.slider-name")),
            )
            .when(self.inline(), |column| {
                column.child(
                    h_flex()
                        .justify_between()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child(format!("{} MiB", MaximumHeap::MINIMUM_MIB))
                        .child(format!("{} MiB", self.limit_mib)),
                )
            });
        h_flex()
            .id("maximum-heap")
            .debug_selector(|| "maximum-heap".into())
            .gap_3()
            .items_center()
            .child(
                Label::new(tr(cx, "settings.memory.editor.maximum"))
                    .text_sm()
                    .when(!self.inline(), |label| label.w_24())
                    .flex_shrink_0(),
            )
            .child(scale)
            .child(
                NumberInput::new(&self.input)
                    .disabled(self.blocked())
                    .stepper(false)
                    .w_24()
                    .when(self.inline(), |field| field.w_32())
                    .flex_none()
                    .accessibility_label(tr(cx, "settings.memory.editor.input-name"))
                    .suffix(Label::new("MiB").text_xs()),
            )
    }

    fn range_error(&self, cx: &App) -> String {
        interpolate(
            tr(cx, "settings.memory.editor.range"),
            &[
                ("min", &MaximumHeap::MINIMUM_MIB.to_string()),
                ("max", &self.limit_mib.to_string()),
            ],
        )
    }
}

impl Drop for MemoryEditor {
    fn drop(&mut self) {
        self.dismiss();
    }
}

impl Render for MemoryEditor {
    fn render(&mut self, _: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let invalid = self.manual && self.heap(cx).is_none();
        if let Target::Instance { global, readonly } = self.target {
            return self
                .instance_group(global, readonly, invalid, cx)
                .into_any_element();
        }
        v_flex()
            .gap_3()
            .child(
                RadioGroup::horizontal("memory-allocation-mode")
                    .children([
                        tr(cx, "settings.memory.automatic"),
                        tr(cx, "settings.memory.editor.manual"),
                    ])
                    .selected_index(Some(usize::from(self.manual)))
                    .on_change(cx.listener(Self::set_mode)),
            )
            .when(self.manual, |form| form.child(self.render_maximum(cx)))
            .child(
                Label::new(tr(cx, "settings.memory.editor.priority"))
                    .text_sm()
                    .text_color(cx.theme().muted_foreground),
            )
            .children(invalid.then(|| {
                Label::new(self.range_error(cx))
                    .text_sm()
                    .text_color(cx.theme().danger)
            }))
            .children(self.error.as_ref().map(|error| {
                Label::new(error.clone())
                    .text_sm()
                    .text_color(cx.theme().danger)
            }))
            .child(
                h_flex()
                    .gap_2()
                    .justify_end()
                    .child(
                        Button::new("cancel-memory")
                            .label(tr(cx, "settings.memory.editor.cancel"))
                            .on_click(cx.listener(|editor, _, window, cx| {
                                editor.dismiss();
                                window.close_dialog(cx);
                            })),
                    )
                    .child(
                        Button::new("save-memory")
                            .primary()
                            .label(tr(cx, "settings.memory.editor.save"))
                            .disabled(invalid || self.pending.is_some())
                            .on_click(cx.listener(Self::save_clicked)),
                    ),
            )
            .into_any_element()
    }
}

impl Target {
    fn initial(self, saved: Option<MaximumHeap>) -> MaximumHeap {
        let suggested = match self {
            Self::Instance { global, .. } => global.and_then(MemoryAllocation::manual_heap),
            Self::Global => None,
        };
        saved.or(suggested).unwrap_or_default()
    }
}

impl MemoryEditor {
    fn input_changed(
        &mut self,
        input: &Entity<InputState>,
        event: &InputEvent,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if matches!(event, InputEvent::PressEnter { .. }) && self.inline() {
            return self.submit(window, cx);
        }
        if !matches!(event, InputEvent::Change) {
            return;
        }
        self.error = None;
        if let Ok(value) = input.read(cx).value().parse::<u32>() {
            let mib = value.clamp(MaximumHeap::MINIMUM_MIB, self.limit_mib);
            self.slider
                .update(cx, |slider, cx| slider.set_value(mib as f32, window, cx));
        }
        cx.notify();
    }

    fn slider_changed(
        &mut self,
        _: &Entity<SliderState>,
        event: &SliderEvent,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let SliderEvent::Change(value) = event else {
            return;
        };
        let mib = (value.end() as u32).clamp(MaximumHeap::MINIMUM_MIB, self.limit_mib);
        self.input
            .update(cx, |input, cx| input.set_value(mib.to_string(), window, cx));
        self.error = None;
        cx.notify();
    }
}
