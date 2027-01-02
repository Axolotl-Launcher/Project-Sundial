// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::num::{NonZeroU32, NonZeroU64};

use axlauncher_core::desktop::settings::{
    DownloadLimitEdit, SettingsCommandError, SettingsRequest, SettingsSnapshot,
};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, AnyElement, Context, DesignIcon, Disableable, Entity, InputEvent, InputState,
    Label, NumberInput, NumberInputEvent, StepAction, Window, library, v_flex,
};

use super::RootView;
use crate::i18n::tr;

pub(super) struct DownloadLimits {
    connections: Entity<InputState>,
    speed: Entity<InputState>,
    saving: Option<DownloadLimitEdit>,
    queued: Option<DownloadLimitEdit>,
    error: Option<String>,
}

impl RootView {
    pub(super) fn new_download_limits(
        loaded: &crate::Loaded,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> DownloadLimits {
        let (connections, speed) = values(loaded.settings.as_ref());
        let limits = DownloadLimits {
            connections: new_field(connections.to_string(), window, cx),
            speed: new_field(speed.to_string(), window, cx),
            saving: None,
            queued: None,
            error: None,
        };
        for input in [&limits.connections, &limits.speed] {
            cx.subscribe_in(input, window, Self::confirm_download_limit)
                .detach();
            cx.subscribe_in(input, window, Self::step_download_limit)
                .detach();
        }
        limits
    }
}

impl DownloadLimits {
    pub(super) fn sync_commit(
        &mut self,
        previous: Option<&SettingsSnapshot>,
        saved: &SettingsSnapshot,
        window: &mut Window,
        cx: &mut axlauncher_ui::App,
    ) {
        if self.saving.is_none() && values(previous) != values(Some(saved)) {
            self.sync(Some(saved), window, cx);
        }
    }

    pub(super) fn sync(
        &mut self,
        settings: Option<&SettingsSnapshot>,
        window: &mut Window,
        cx: &mut axlauncher_ui::App,
    ) {
        let (connections, speed) = values(settings);
        self.connections.update(cx, |input, cx| {
            input.set_value(connections.to_string(), window, cx)
        });
        self.speed.update(cx, |input, cx| {
            input.set_value(speed.to_string(), window, cx)
        });
    }

    fn draft(
        &self,
        input: &Entity<InputState>,
        cx: &axlauncher_ui::App,
    ) -> Option<DownloadLimitEdit> {
        let text = input.read(cx).value();
        if input == &self.connections {
            return Some(DownloadLimitEdit {
                connections: Some(text.parse::<NonZeroU32>().ok()?),
                bytes_per_second: None,
            });
        }
        let speed = if text.is_empty() {
            0
        } else {
            text.parse().ok()?
        };
        Some(DownloadLimitEdit {
            connections: None,
            bytes_per_second: Some(speed),
        })
    }

    fn changed(&self, draft: DownloadLimitEdit, saved: Option<&SettingsSnapshot>) -> bool {
        let (count, speed) = values(saved);
        let pending = self.saving.unwrap_or_default();
        let queued = self.queued.unwrap_or_default();
        let count = queued
            .connections
            .or(pending.connections)
            .map_or(count, NonZeroU32::get);
        let speed = queued
            .bytes_per_second
            .or(pending.bytes_per_second)
            .unwrap_or(speed);
        draft.connections.is_some_and(|n| n.get() != count)
            || draft.bytes_per_second.is_some_and(|n| n != speed)
    }

    fn enqueue(&mut self, edit: DownloadLimitEdit) {
        let queued = self.queued.get_or_insert_default();
        queued.connections = edit.connections.or(queued.connections);
        queued.bytes_per_second = edit.bytes_per_second.or(queued.bytes_per_second);
    }
}

fn values(settings: Option<&SettingsSnapshot>) -> (u32, u64) {
    let defaults = SettingsSnapshot::default();
    let settings = settings.unwrap_or(&defaults);
    (
        settings.download_connections().get(),
        settings.download_speed_limit().map_or(0, NonZeroU64::get),
    )
}

impl RootView {
    fn confirm_download_limit(
        &mut self,
        input: &Entity<InputState>,
        event: &InputEvent,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if matches!(event, InputEvent::Blur | InputEvent::PressEnter { .. }) {
            self.save_download_limits(
                input,
                matches!(event, InputEvent::PressEnter { .. }),
                window,
                cx,
            );
        }
    }

    fn step_download_limit(
        &mut self,
        input: &Entity<InputState>,
        NumberInputEvent::Step(action): &NumberInputEvent,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if self.settings_readonly() {
            return;
        }
        let (min, max) = if input == &self.download_limits.connections {
            (1, u64::from(u32::MAX))
        } else {
            (0, u64::MAX)
        };
        let text = input.read(cx).value();
        let current = if text.is_empty() {
            Some(0)
        } else {
            text.parse::<u64>().ok()
        };
        let Some(current) = current.filter(|&n| n <= max) else {
            self.save_download_limits(input, true, window, cx);
            return;
        };
        let next = match action {
            StepAction::Increment => current.saturating_add(1),
            StepAction::Decrement => current.saturating_sub(1),
        }
        .clamp(min, max);
        input.update(cx, |state, cx| {
            state.set_value(next.to_string(), window, cx)
        });
        self.save_download_limits(input, true, window, cx);
    }

    fn save_download_limits(
        &mut self,
        input: &Entity<InputState>,
        explicit: bool,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if self.settings_readonly() {
            return;
        }
        let Some(draft) = self.download_limits.draft(input, cx) else {
            self.download_limits.error = Some(tr(cx, "settings.downloads.invalid").to_owned());
            cx.notify();
            return;
        };
        self.download_limits.error = None;
        if input == &self.download_limits.speed && input.read(cx).value().is_empty() {
            self.download_limits
                .speed
                .update(cx, |state, cx| state.set_value("0", window, cx));
        }
        if explicit || self.download_limits.changed(draft, self.settings.as_ref()) {
            self.submit_download_limits(draft, window, cx);
        }
        cx.notify();
    }

    fn submit_download_limits(
        &mut self,
        draft: DownloadLimitEdit,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if self.download_limits.saving.is_some() {
            self.download_limits.enqueue(draft);
            return;
        }
        let Some(service) = self
            .settings_client
            .as_ref()
            .filter(|_| !self.settings_readonly())
        else {
            return;
        };
        self.download_limits.saving = Some(draft);
        let reply = service.submit(SettingsRequest::DownloadLimits(draft));
        self.submit_settings(
            "settings.downloads",
            reply,
            Self::finish_download_limits,
            window,
            cx,
        );
    }

    fn finish_download_limits(
        &mut self,
        result: Result<(), SettingsCommandError>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.download_limits.saving = None;
        if let Some(queued) = self.download_limits.queued.take() {
            self.submit_download_limits(queued, window, cx);
        } else if let Err(error) = result {
            self.download_limits.error = Some(error.to_string());
        }
        cx.notify();
    }

    pub(super) fn render_download_limits(&self, cx: &Context<'_, Self>) -> AnyElement {
        let limits = &self.download_limits;
        let disabled = self.settings_readonly() || self.settings_client.is_none();
        let connections = tr(cx, "settings.downloads.connections");
        let speed = tr(cx, "settings.downloads.speed");
        library::settings_group(tr(cx, "settings.downloads.title"), DesignIcon::Download, cx)
            .id("download-limits")
            .child(
                v_flex()
                    .child(limit_field(
                        "download-connections",
                        connections,
                        &limits.connections,
                        disabled,
                        None,
                        cx,
                    ))
                    .child(limit_field(
                        "download-speed-limit",
                        speed,
                        &limits.speed,
                        disabled,
                        Some(tr(cx, "settings.downloads.unlimited")),
                        cx,
                    ))
                    .when_some(limits.error.clone(), |column, error| {
                        column.child(
                            Label::new(error)
                                .id("download-limit-error")
                                .text_sm()
                                .text_color(cx.theme().danger),
                        )
                    }),
            )
            .into_any_element()
    }
}

fn new_field(
    value: String,
    window: &mut Window,
    cx: &mut axlauncher_ui::App,
) -> Entity<InputState> {
    cx.new(|cx| {
        let mut input = InputState::new(window, cx)
            .default_value(value)
            .validate(|text, _| text.bytes().all(|byte| byte.is_ascii_digit()));
        input.set_step(None, window, cx);
        input
    })
}

fn limit_field(
    id: &'static str,
    label: &'static str,
    input: &Entity<InputState>,
    disabled: bool,
    hint: Option<&'static str>,
    cx: &axlauncher_ui::App,
) -> axlauncher_ui::Div {
    let caption = v_flex()
        .gap_1()
        .child(Label::new(label).id(id).text_sm())
        .children(hint.map(|hint| {
            Label::new(hint)
                .text_xs()
                .text_color(cx.theme().muted_foreground)
        }));
    let field = axlauncher_ui::div()
        .debug_selector(move || id.into())
        .w_48()
        .child(
            NumberInput::new(input)
                .accessibility_label(label)
                .disabled(disabled),
        );
    library::preference_row(caption, field, cx)
}
