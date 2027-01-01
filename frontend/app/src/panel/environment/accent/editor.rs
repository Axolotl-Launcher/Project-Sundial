// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::cell::Cell;

use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    Accent, AccentPreview, ActiveTheme, App, Button, ButtonVariants, ColorPicked, ColorPicker,
    Context, Disableable, Div, Entity, Focusable, InputEvent, InputState, IntoElement, Palette,
    Render, WeakEntity, Window, WindowExt, div, h_flex, open_quiet_dialog, px, rgb, text_input,
    v_flex,
};

use super::{RootView, color, hex, swatch};
use crate::{accent_for, i18n::tr, palette_for};

pub(super) fn open(view: &RootView, window: &mut Window, cx: &mut Context<'_, RootView>) {
    let owner = cx.weak_entity();
    let editor = cx.new(|cx| Editor::new(view, owner, window, cx));
    let first = Cell::new(true);
    open_quiet_dialog(window, cx, move |dialog, window, cx| {
        if first.replace(false) {
            let focus = editor.read(cx).input.read(cx).focus_handle(cx);
            focus.focus(window, cx);
        }
        let confirm = editor.clone();
        dialog
            .title(tr(cx, "settings.accent.custom"))
            .width(px(400.))
            .on_ok(move |_, window, cx| {
                confirm.update(cx, |editor, cx| editor.apply(window, cx));
                false
            })
            .child(editor.clone())
    });
}

pub(super) fn parse_hex(text: &str) -> Option<[u8; 3]> {
    let text = text.trim();
    let digits = text.strip_prefix('#').unwrap_or(text);
    if digits.len() != 6 || !digits.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    let [_, r, g, b] = u32::from_str_radix(digits, 16).ok()?.to_be_bytes();
    Some([r, g, b])
}

struct Editor {
    owner: WeakEntity<RootView>,
    input: Entity<InputState>,
    picker: Entity<ColorPicker>,
    recent: Vec<[u8; 3]>,
    draft: Accent,
    palette: Palette,
    sample: AccentPreview,
    valid: bool,
}

impl Editor {
    fn new(
        view: &RootView,
        owner: WeakEntity<RootView>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Self {
        let draft = accent_for(view.accent);
        let input = cx.new(|cx| InputState::new(window, cx).default_value(hex(draft.rgb)));
        let picker = cx.new(|cx| {
            ColorPicker::new(
                draft.rgb,
                tr(cx, "settings.accent.hue"),
                tr(cx, "settings.accent.saturation"),
            )
        });
        cx.subscribe_in(&input, window, Self::edited).detach();
        cx.subscribe_in(
            &picker,
            window,
            |editor, _, event: &ColorPicked, window, cx| {
                editor.choose(event.0, window, cx);
            },
        )
        .detach();
        Self {
            owner,
            input,
            picker,
            draft,
            recent: view.recent_accents.clone(),
            palette: palette_for(view.theme),
            sample: AccentPreview::current(cx),
            valid: true,
        }
    }

    fn edited(
        &mut self,
        _: &Entity<InputState>,
        event: &InputEvent,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        match event {
            InputEvent::Change => {
                let value = parse_hex(&self.input.read(cx).value());
                self.valid = value.is_some();
                if let Some(color) = value {
                    self.update_color(color, cx);
                }
                cx.notify();
            }
            InputEvent::PressEnter {
                secondary: false,
                shift: false,
            } => self.apply(window, cx),
            _ => {}
        }
    }

    fn update_color(&mut self, value: [u8; 3], cx: &mut Context<'_, Self>) {
        if self.draft.rgb == value {
            return;
        }
        self.draft.rgb = value;
        self.sample = self.draft.preview(self.palette);
        self.picker
            .update(cx, |picker, cx| picker.set_rgb(value, cx));
    }

    fn choose(&mut self, value: [u8; 3], window: &mut Window, cx: &mut Context<'_, Self>) {
        if self.valid && self.draft.rgb == value {
            return;
        }
        self.valid = true;
        self.update_color(value, cx);
        self.input
            .update(cx, |input, cx| input.set_value(hex(value), window, cx));
        cx.notify();
    }

    fn apply(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let Some(value) = parse_hex(&self.input.read(cx).value()) else {
            return;
        };
        if let Some(owner) = self.owner.upgrade() {
            owner.update(cx, |view, cx| {
                if !view.appearance_readonly() {
                    view.choose_color(value, window, cx);
                }
            });
        }
        window.close_dialog(cx);
    }

    fn recent_colors(&self, cx: &Context<'_, Self>) -> Div {
        let chips = self.recent.iter().copied().enumerate().map(|(i, value)| {
            swatch(
                ("recent-accent", i),
                hex(value),
                value,
                self.draft.rgb == value,
                cx,
            )
            .debug_selector(move || format!("recent-accent-{i}").into())
            .on_click(cx.listener(move |editor, _, window, cx| editor.choose(value, window, cx)))
        });
        h_flex()
            .gap_2()
            .flex_wrap()
            .text_xs()
            .text_color(cx.theme().muted_foreground)
            .child(tr(cx, "settings.accent.recent"))
            .child(h_flex().gap_1().children(chips))
    }

    fn hex_field(&self, cx: &App) -> Div {
        let chip = div()
            .size_5()
            .rounded_full()
            .border_1()
            .border_color(cx.theme().input)
            .bg(rgb(color(self.draft.rgb)));
        let field = text_input(&self.input, false, cx)
            .id("accent-hex")
            .aria_label(tr(cx, "settings.accent.hex"))
            .prefix(chip)
            .cleanable(false);
        let hint = if self.valid {
            div()
                .text_color(cx.theme().muted_foreground)
                .child(tr(cx, "settings.accent.hint"))
        } else {
            div()
                .text_color(cx.theme().danger)
                .child(tr(cx, "settings.accent.error"))
        };
        v_flex()
            .gap_1()
            .child(
                h_flex()
                    .gap_3()
                    .text_sm()
                    .child("HEX")
                    .child(div().flex_1().child(field)),
            )
            .child(hint.text_xs())
    }

    fn actions(&self, cx: &Context<'_, Self>) -> Div {
        h_flex()
            .justify_end()
            .gap_2()
            .child(
                Button::new("accent-cancel")
                    .rounded_full()
                    .debug_selector(|| "accent-cancel".into())
                    .label(tr(cx, "settings.accent.cancel"))
                    .on_click(|_, window, cx| window.close_dialog(cx)),
            )
            .child(
                Button::new("accent-apply")
                    .rounded_full()
                    .debug_selector(|| "accent-apply".into())
                    .label(tr(cx, "settings.accent.apply"))
                    .primary()
                    .disabled(!self.valid)
                    .on_click(cx.listener(|editor, _, window, cx| editor.apply(window, cx))),
            )
    }
}

fn preview(colors: AccentPreview, cx: &App) -> Div {
    let tab = div()
        .py_1()
        .border_b_2()
        .border_color(rgb(colors.indicator))
        .text_color(rgb(colors.label))
        .child(tr(cx, "settings.accent.preview"));
    let selected = div()
        .rounded_full()
        .px_2()
        .py_1()
        .bg(rgb(colors.selected))
        .text_color(rgb(colors.label))
        .child(tr(cx, "settings.accent.selected"));
    let button = div()
        .rounded_md()
        .px_3()
        .py_1()
        .bg(rgb(colors.button))
        .text_color(cx.theme().primary_foreground)
        .child(tr(cx, "settings.accent.button"));
    h_flex()
        .w_full()
        .min_w_0()
        .overflow_hidden()
        .rounded_lg()
        .text_xs()
        .bg(rgb(colors.card))
        .child(div().w_2().h_full().bg(rgb(colors.sidebar)))
        .child(
            h_flex()
                .flex_1()
                .flex_wrap()
                .gap_3()
                .p_2()
                .justify_between()
                .child(tab)
                .child(selected)
                .child(button),
        )
}

impl Render for Editor {
    fn render(&mut self, _: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        v_flex()
            .w_full()
            .gap_3()
            .child(self.picker.clone())
            .child(self.hex_field(cx))
            .when(!self.recent.is_empty(), |body| {
                body.child(self.recent_colors(cx))
            })
            .child(preview(self.sample, cx))
            .child(self.actions(cx))
    }
}
