// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Settings controls for the shared download worker.

use std::num::{NonZeroU32, NonZeroU64};

use axlauncher_core::desktop::settings::{SettingsCommandError, SettingsRequest, SettingsSnapshot};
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
    saving: bool,
    queued: Option<(NonZeroU32, u64)>,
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
            saving: false,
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

    fn draft(&self, cx: &axlauncher_ui::App) -> Option<(NonZeroU32, u64)> {
        let connections = self
            .connections
            .read(cx)
            .value()
            .parse::<NonZeroU32>()
            .ok()?;
        let speed = self.speed.read(cx).value();
        let bytes = if speed.is_empty() {
            0
        } else {
            speed.parse::<u64>().ok()?
        };
        Some((connections, bytes))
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
    pub(in crate::panel) fn sync_download_limits(
        &mut self,
        saved: &SettingsSnapshot,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if !self.download_limits.saving && values(self.settings.as_ref()) != values(Some(saved)) {
            self.download_limits.sync(Some(saved), window, cx);
        }
    }

    fn confirm_download_limit(
        &mut self,
        _: &Entity<InputState>,
        event: &InputEvent,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if matches!(event, InputEvent::Blur | InputEvent::PressEnter { .. }) {
            self.save_download_limits(window, cx);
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
            self.save_download_limits(window, cx);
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
        self.save_download_limits(window, cx);
    }

    fn save_download_limits(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if self.settings_readonly() {
            return;
        }
        let Some(draft) = self.download_limits.draft(cx) else {
            self.download_limits.error = Some(tr(cx, "settings.downloads.invalid").to_owned());
            cx.notify();
            return;
        };
        self.download_limits.error = None;
        if self.download_limits.speed.read(cx).value().is_empty() {
            self.download_limits
                .speed
                .update(cx, |state, cx| state.set_value("0", window, cx));
        }
        self.submit_download_limits(draft, window, cx);
        cx.notify();
    }

    fn submit_download_limits(
        &mut self,
        draft: (NonZeroU32, u64),
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        // Keep only the latest confirmed pair while an earlier write is in flight.
        if self.download_limits.saving {
            self.download_limits.queued = Some(draft);
            return;
        }
        let (connections, speed) = draft;
        if values(self.settings.as_ref()) == (connections.get(), speed) {
            return;
        }
        let Some(service) = self
            .settings_client
            .as_ref()
            .filter(|_| !self.settings_readonly())
        else {
            return;
        };
        self.download_limits.saving = true;
        let reply = service.submit(SettingsRequest::DownloadLimits {
            connections,
            bytes_per_second: NonZeroU64::new(speed),
        });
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
        self.download_limits.saving = false;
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
        // Handle integer steps explicitly so a step commits immediately without rounding via f64.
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
