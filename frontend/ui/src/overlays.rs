// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Quiet overlays use GPUI Kit's window-scoped dismissal and focus handling.

use gpui_kit::base::{Transition, transition};
use gpui_kit::component::dialog::Dialog;
use gpui_kit::prelude::FluentBuilder;

use crate::palette::{overlay_border, overlay_surface};
use crate::surfaces::menu_surface;
use crate::{
    ActiveTheme, Anchor, AnyElement, App, Button, ButtonVariants, DialogEntrance, DialogFooter,
    Disableable, ElementId, Icon, IconName, IntoElement, ParentElement, SharedString, Styled,
    Window, WindowExt, div, primary_button, secondary_button, tokens,
};

/// A single Smoke layer for the entire dialog stack, including mid-flight dismissal.
pub fn dialog_smoke(window: &mut Window, cx: &mut App) -> Option<crate::Div> {
    let open = window.has_active_dialog(cx);
    let tokens = cx.theme().motion_tokens();
    let timing = Transition::new(tokens.duration_normal).easing(tokens.easing_enter.clone());
    let visibility = transition(
        "dialog-smoke",
        if open { 1_f32 } else { 0. },
        timing,
        window,
        cx,
    );
    (visibility > 0.).then(|| {
        let radii = gpui_kit::component::window_corner_radii(window, cx);
        div()
            .absolute()
            .inset_0()
            .rounded_tl(radii.top_left)
            .rounded_tr(radii.top_right)
            .rounded_bl(radii.bottom_left)
            .rounded_br(radii.bottom_right)
            .bg(crate::rgba(0x0000004D))
            .opacity(visibility)
    })
}

/// Opens a centered dialog. Kit handles Escape, backdrop dismissal and focus restoration.
/// The builder can set a title, add form content and veto dismissal while saving.
pub fn open_quiet_dialog(
    window: &mut Window,
    cx: &mut App,
    build: impl Fn(Dialog, &mut Window, &mut App) -> Dialog + 'static,
) {
    window.open_dialog(cx, move |dialog, window, cx| {
        let dialog = dialog
            .centered()
            .width(tokens::DIALOG_WIDTH)
            .entrance(DialogEntrance::FadeSlide)
            .p_5()
            .bg(overlay_surface(cx))
            .border_color(overlay_border(cx))
            .rounded(tokens::DIALOG_RADIUS);
        build(dialog, window, cx)
    });
}

/// Determines the emphasis and dismissal policy of a confirmation dialog.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ConfirmationKind {
    Standard,
    Destructive,
}

/// Opens an explicit confirmation. The action runs after closing the dialog.
/// Destructive confirmations close only through their buttons. Enter on the
/// surface itself never confirms either variant.
pub fn open_quiet_confirmation(
    window: &mut Window,
    cx: &mut App,
    kind: ConfirmationKind,
    title: impl Into<SharedString>,
    description: impl Into<SharedString>,
    actions: (impl Into<SharedString>, impl Into<SharedString>),
    action: impl Fn(&mut Window, &mut App) + 'static,
) {
    let (title, description, cancel, confirm) = (
        title.into(),
        description.into(),
        actions.0.into(),
        actions.1.into(),
    );
    let action = std::rc::Rc::new(action);
    let destructive = kind == ConfirmationKind::Destructive;
    window.open_alert_dialog(cx, move |dialog, _, cx| {
        let action = action.clone();
        let cancel = secondary_button("quiet-confirmation-cancel", false, cx)
            .label(cancel.clone())
            .on_click(|_, window, cx| window.close_dialog(cx));
        let confirm_button = if destructive {
            Button::new("quiet-confirmation-action")
                .danger()
                .h(tokens::CONTROL_HEIGHT)
                .rounded(tokens::CONTROL_RADIUS)
        } else {
            primary_button("quiet-confirmation-action", false, cx)
        };
        let confirm = confirm_button
            .label(confirm.clone())
            .on_click(move |_, window, cx| {
                window.close_dialog(cx);
                action(window, cx);
            });
        dialog
            .centered()
            .width(tokens::DIALOG_WIDTH)
            .entrance(DialogEntrance::FadeSlide)
            .keyboard(!destructive)
            .on_ok(|_, _, _| false)
            .p_5()
            .bg(overlay_surface(cx))
            .border_color(overlay_border(cx))
            .rounded(tokens::DIALOG_RADIUS)
            .when(destructive, |dialog| dialog.icon(danger_icon(cx)))
            .title(title.clone())
            .description(description.clone())
            .footer(DialogFooter::new().child(cancel).child(confirm))
    });
}

fn danger_icon(cx: &App) -> impl IntoElement + use<> {
    let red = cx.theme().danger;
    div()
        .flex()
        .items_center()
        .justify_center()
        .size(tokens::CONTROL_HEIGHT)
        .rounded_full()
        .bg(red.opacity(0.16))
        .child(Icon::new(IconName::TriangleAlert).text_color(red))
}

/// Builds an anchored surface for controls that operate directly in the popup.
/// Pass a stable ID and a button without an independent click handler.
pub fn quiet_popover(
    id: impl Into<ElementId>,
    trigger: Button,
    disabled: bool,
    cx: &App,
    content: impl IntoElement,
) -> AnyElement {
    quiet_popover_at(id, trigger, Anchor::TopLeft, disabled, cx, content)
}

/// Opens the popover on the side named by nchor, for triggers near a window edge.
pub fn quiet_popover_at(
    id: impl Into<ElementId>,
    trigger: Button,
    anchor: Anchor,
    disabled: bool,
    cx: &App,
    content: impl IntoElement,
) -> AnyElement {
    if disabled {
        return trigger.disabled(true).into_any_element();
    }
    let surface = menu_surface(cx)
        .p(tokens::MENU_PADDING)
        .child(content)
        .into_any_element();
    crate::menu::anchored_element_popup(id.into(), trigger, anchor, true, surface)
}

/// Anchors a view to a trigger the caller draws for the popup's open state.
///
/// The view is built when the popup opens, takes focus, and closes the popup by
/// emitting `DismissEvent`.
pub fn quiet_view_popover<V>(
    id: impl Into<ElementId>,
    anchor: Anchor,
    trigger: impl FnOnce(bool, &App) -> AnyElement + 'static,
    build: impl Fn(&mut Window, &mut App) -> crate::Entity<V> + 'static,
) -> AnyElement
where
    V: crate::Render + crate::Focusable + crate::EventEmitter<crate::DismissEvent> + 'static,
{
    crate::menu::anchored_view_popup_for(id.into(), Box::new(trigger), anchor, true, build)
}
