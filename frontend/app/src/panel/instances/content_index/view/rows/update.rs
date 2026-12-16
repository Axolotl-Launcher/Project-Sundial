// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::{RowAction, RowHandler};
use crate::i18n::{interpolate, tr};
use axlauncher_core::desktop::content::UpdateState;
use axlauncher_ui::{
    App, Button, DesignIcon, Disableable, ElementId, Sizable, Styled,
    library::{self, Tone},
    px,
};
use std::rc::Rc;
pub(super) fn update_button(
    path: &str,
    label: String,
    busy: bool,
    action: Rc<RowHandler>,
    cx: &App,
) -> Button {
    let path = path.to_owned();
    library::button(
        ElementId::Name(format!("content-update:{path}").into()),
        Tone::Normal,
        cx,
    )
    .icon(DesignIcon::CircleArrowUp)
    .label(tr(cx, "library.update"))
    .tooltip(label)
    .disabled(busy)
    .h(px(28.))
    .small()
    .on_click(move |_, window, cx| action(RowAction::Upgrade(path.clone()), window, cx))
}

/// The update tooltip, or nothing when the row has no update to offer.
pub(super) fn update(state: &UpdateState, cx: &App) -> Option<String> {
    match state {
        UpdateState::Available {
            version,
            stale: true,
        } => Some(interpolate(
            tr(cx, "content-index.stale-version"),
            &[("version", &version.label)],
        )),
        UpdateState::Available {
            version,
            stale: false,
        } => Some(interpolate(
            tr(cx, "content-index.update-to"),
            &[("version", &version.label)],
        )),
        UpdateState::NotApplicable | UpdateState::Unchecked | UpdateState::UpToDate { .. } => None,
    }
}
