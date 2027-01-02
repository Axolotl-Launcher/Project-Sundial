// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_core::desktop::downloads::{SourceName, SourceState, SourceStatus};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{ActiveTheme, App, IntoElement, Label, h_flex, v_flex};

use crate::i18n::tr;

pub(super) fn section(sources: &[SourceStatus], cx: &App) -> impl IntoElement + use<> {
    v_flex()
        .id("download-sources")
        .gap_2()
        .p_3()
        .border_1()
        .border_color(cx.theme().border)
        .rounded(cx.theme().radius)
        .child(
            row(
                "heading",
                [
                    tr(cx, "downloads.sources.title"),
                    tr(cx, "downloads.sources.state"),
                    tr(cx, "downloads.sources.latency"),
                    tr(cx, "downloads.sources.rate"),
                ],
            )
            .id("download-source-heading")
            .text_color(cx.theme().muted_foreground),
        )
        .children(sources.iter().map(|sample| {
            let latency = sample.latency.map(|d| format!("{} ms", d.as_millis()));
            let rate = sample.bytes_per_second.map(format_rate);
            row(
                "source",
                [
                    name(sample.name, cx),
                    state(sample.state, cx),
                    latency.as_deref().unwrap_or("—"),
                    rate.as_deref().unwrap_or("—"),
                ],
            )
            .id(("download-source", sample.name as usize))
        }))
}

fn row(kind: &'static str, [source, status, latency, rate]: [&str; 4]) -> axlauncher_ui::Div {
    h_flex()
        .w_full()
        .gap_2()
        .text_sm()
        .child(
            h_flex().flex_1().min_w_0().child(
                Label::new(source.to_owned())
                    .id(format!("download-source-{kind}-name"))
                    .text_sm(),
            ),
        )
        .child(
            h_flex().w_20().flex_none().child(
                Label::new(status.to_owned())
                    .id(format!("download-source-{kind}-status"))
                    .text_sm(),
            ),
        )
        .child(
            h_flex()
                .w_16()
                .debug_selector(move || format!("{kind}-latency"))
                .flex_none()
                .justify_end()
                .child(
                    Label::new(latency.to_owned())
                        .id(format!("download-source-{kind}-latency"))
                        .text_sm(),
                ),
        )
        .child(
            h_flex()
                .w_24()
                .debug_selector(move || format!("{kind}-rate"))
                .flex_none()
                .justify_end()
                .child(
                    Label::new(rate.to_owned())
                        .id(format!("download-source-{kind}-rate"))
                        .text_sm(),
                ),
        )
}

fn format_rate(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{bytes} B/s")
    } else if bytes < 1024 * 1024 {
        format!("{:.0} KiB/s", bytes as f64 / 1024.)
    } else {
        format!("{:.2} MiB/s", bytes as f64 / super::MIB)
    }
}

fn name(source: SourceName, cx: &App) -> &'static str {
    match source {
        SourceName::Mojang => "Mojang",
        SourceName::MinecraftAssets => tr(cx, "downloads.sources.assets"),
        SourceName::MinecraftLibraries => tr(cx, "downloads.sources.libraries"),
        SourceName::Modrinth => "Modrinth",
        SourceName::CurseForge => "CurseForge",
        SourceName::Forge => "Forge",
        SourceName::NeoForge => "NeoForge",
        SourceName::Fabric => "Fabric",
        SourceName::MavenCentral => "Maven Central",
        SourceName::Bmclapi => "BMCLAPI",
        SourceName::Mcim => "MCIM",
        SourceName::Aliyun => tr(cx, "downloads.sources.aliyun"),
        SourceName::Other => tr(cx, "downloads.sources.other"),
    }
}

fn state(state: SourceState, cx: &App) -> &'static str {
    tr(
        cx,
        match state {
            SourceState::Ready => "downloads.sources.ready",
            SourceState::Degraded => "downloads.sources.degraded",
            SourceState::Open => "downloads.sources.open",
            SourceState::Probe => "downloads.sources.probe",
        },
    )
}

#[cfg(test)]
#[path = "../../../../../tests/frontend/app/src/panel/downloads/sources.rs"]
mod tests;
