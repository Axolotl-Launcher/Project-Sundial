// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Quiet overlays use GPUI Kit's window-scoped dismissal and focus handling.

use gpui_kit::base::{Transition, transition};
use gpui_kit::component::dialog::{Dialog, DialogButtonProps, DialogContent};
use gpui_kit::prelude::FluentBuilder;

use crate::palette::{overlay_border, overlay_surface};
use crate::surfaces::menu_surface;
use crate::{
    ActiveTheme, Anchor, AnyElement, App, Button, ButtonVariants, ClickEvent, DialogEntrance,
    DialogFooter, Disableable, ElementId, Icon, IconName, InteractiveElement, IntoElement,
    ParentElement, Pixels, SharedString, StyleRefinement, Styled, Window, WindowExt, div,
    primary_button, px, secondary_button, tokens, v_flex,
};

/// Slack around dialog content so outward focus rings are not clipped by the
/// dialog's inner scrolling viewport.
pub const DIALOG_RING_ROOM: Pixels = px(4.);

/// The padded wrapper used inside quiet dialog bodies.
pub fn quiet_dialog_body() -> crate::Div {
    v_flex()
        .w_full()
        .min_w_0()
        .py(DIALOG_RING_ROOM)
        .debug_selector(|| "quiet-dialog-body".into())
}

/// Builder for quiet dialog content. Children are collected and wrapped in a
/// padded body so outward focus rings stay inside the dialog's clipped viewport.
pub struct QuietDialog {
    inner: Dialog,
    body: Vec<AnyElement>,
    content: Option<Box<dyn Fn(DialogContent, &mut Window, &mut App) -> DialogContent>>,
}

impl QuietDialog {
    fn new(inner: Dialog) -> Self {
        Self {
            inner,
            body: Vec::new(),
            content: None,
        }
    }

    fn finish(self) -> Dialog {
        let mut inner = self.inner;
        if let Some(builder) = self.content {
            inner = inner.content(pad_content_builder(builder));
        }
        if !self.body.is_empty() {
            inner = inner.child(quiet_dialog_body().children(self.body));
        }
        inner
    }

    /// The heading is padded to keep its content clear of the dialog's clipped viewport.
    pub fn title(mut self, title: impl IntoElement) -> Self {
        self.inner = self
            .inner
            .title(div().w_full().py(DIALOG_RING_ROOM).child(title));
        self
    }

    /// The builder can replace or decorate the content before quiet body padding is applied.
    pub fn content<F>(mut self, builder: F) -> Self
    where
        F: Fn(DialogContent, &mut Window, &mut App) -> DialogContent + 'static,
    {
        self.content = Some(Box::new(builder));
        self
    }

    /// The supplied element opens the dialog when activated.
    pub fn trigger(mut self, trigger: impl IntoElement) -> Self {
        self.inner = self.inner.trigger(trigger);
        self
    }

    /// The supplied element appears in the dialog's footer region.
    pub fn footer(mut self, footer: impl IntoElement) -> Self {
        self.inner = self.inner.footer(footer);
        self
    }

    /// These properties customize the dialog's built-in action buttons.
    pub fn button_props(mut self, button_props: DialogButtonProps) -> Self {
        self.inner = self.inner.button_props(button_props);
        self
    }

    /// This callback runs after the dialog is dismissed.
    pub fn on_close(
        mut self,
        on_close: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.inner = self.inner.on_close(on_close);
        self
    }

    /// This callback handles activation of the dialog's confirm action.
    pub fn on_ok(
        mut self,
        on_ok: impl Fn(&ClickEvent, &mut Window, &mut App) -> bool + 'static,
    ) -> Self {
        self.inner = self.inner.on_ok(on_ok);
        self
    }

    /// This callback handles activation of the dialog's cancel action.
    pub fn on_cancel(
        mut self,
        on_cancel: impl Fn(&ClickEvent, &mut Window, &mut App) -> bool + 'static,
    ) -> Self {
        self.inner = self.inner.on_cancel(on_cancel);
        self
    }

    /// Shows or hides the close button.
    pub fn close_button(mut self, close_button: bool) -> Self {
        self.inner = self.inner.close_button(close_button);
        self
    }

    /// This distance separates the dialog from the top edge of its window.
    pub fn margin_top(mut self, margin_top: impl Into<Pixels>) -> Self {
        self.inner = self.inner.margin_top(margin_top);
        self
    }

    /// Centers the dialog.
    pub fn centered(mut self) -> Self {
        self.inner = self.inner.centered();
        self
    }

    /// The requested width constrains the dialog's horizontal size.
    pub fn w(mut self, width: impl Into<Pixels>) -> Self {
        self.inner = self.inner.w(width);
        self
    }

    /// The dialog's horizontal size uses this width constraint.
    pub fn width(mut self, width: impl Into<Pixels>) -> Self {
        self.inner = self.inner.width(width);
        self
    }

    /// This value caps the dialog's maximum horizontal size.
    pub fn max_w(mut self, max_width: impl Into<Pixels>) -> Self {
        self.inner = self.inner.max_w(max_width);
        self
    }

    /// Shows or hides the overlay.
    pub fn overlay(mut self, overlay: bool) -> Self {
        self.inner = self.inner.overlay(overlay);
        self
    }

    /// Allows or prevents closing from the overlay.
    pub fn overlay_closable(mut self, overlay_closable: bool) -> Self {
        self.inner = self.inner.overlay_closable(overlay_closable);
        self
    }

    /// Enables or disables keyboard dismissal.
    pub fn keyboard(mut self, keyboard: bool) -> Self {
        self.inner = self.inner.keyboard(keyboard);
        self
    }

    /// This transition animates the dialog's entrance.
    pub fn entrance(mut self, entrance: DialogEntrance) -> Self {
        self.inner = self.inner.entrance(entrance);
        self
    }
}

impl ParentElement for QuietDialog {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.body.extend(elements);
    }
}

impl Styled for QuietDialog {
    fn style(&mut self) -> &mut StyleRefinement {
        self.inner.style()
    }
}

fn pad_content_builder(
    builder: Box<dyn Fn(DialogContent, &mut Window, &mut App) -> DialogContent>,
) -> impl Fn(DialogContent, &mut Window, &mut App) -> DialogContent {
    move |content, window, cx| builder(content, window, cx).py(DIALOG_RING_ROOM)
}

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
    build: impl Fn(QuietDialog, &mut Window, &mut App) -> QuietDialog + 'static,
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
        build(QuietDialog::new(dialog), window, cx).finish()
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
