// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_core::desktop::ai_server::Model;

pub(super) fn option_number(value: Option<u64>) -> String {
    value.map_or_else(|| "—".to_owned(), |value| value.to_string())
}

pub(super) fn option_price(value: Option<f64>) -> String {
    value.map_or_else(|| "—".to_owned(), |value| format!("{value:.2}"))
}

pub(super) fn features(model: &Model) -> String {
    let mut text = String::new();
    let flags = [
        (model.capabilities.tools, "tools"),
        (model.capabilities.reasoning, "reasoning"),
        (model.capabilities.cache, "cache"),
        (model.capabilities.structured_output, "structured"),
    ];
    for (enabled, label) in flags {
        if !enabled {
            continue;
        }
        if text.is_empty() {
            text = label.to_owned();
        } else {
            text = format!("{text}, {label}");
        }
    }
    if text.is_empty() {
        "—".to_owned()
    } else {
        text
    }
}
