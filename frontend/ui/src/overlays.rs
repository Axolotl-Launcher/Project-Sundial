// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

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

pub const DIALOG_RING_ROOM: Pixels = px(4.);

pub fn quiet_dialog_body() -> crate::Div {
    v_flex()
        .w_full()
        .min_w_0()
        .py(DIALOG_RING_ROOM)
        .debug_selector(|| "quiet-dialog-body".into())
}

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

    pub fn title(mut self, title: impl IntoElement) -> Self {
        self.inner = self
            .inner
            .title(div().w_full().py(DIALOG_RING_ROOM).child(title));
        self
    }

    pub fn content<F>(mut self, builder: F) -> Self
    where
        F: Fn(DialogContent, &mut Window, &mut App) -> DialogContent + 'static,
    {
        self.content = Some(Box::new(builder));
        self
    }

    pub fn trigger(mut self, trigger: impl IntoElement) -> Self {
        self.inner = self.inner.trigger(trigger);
        self
    }

    pub fn footer(mut self, footer: impl IntoElement) -> Self {
        self.inner = self.inner.footer(footer);
        self
    }

    pub fn button_props(mut self, button_props: DialogButtonProps) -> Self {
        self.inner = self.inner.button_props(button_props);
        self
    }

    pub fn on_close(
        mut self,
        on_close: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.inner = self.inner.on_close(on_close);
        self
    }

    pub fn on_ok(
        mut self,
        on_ok: impl Fn(&ClickEvent, &mut Window, &mut App) -> bool + 'static,
    ) -> Self {
        self.inner = self.inner.on_ok(on_ok);
        self
    }

    pub fn on_cancel(
        mut self,
        on_cancel: impl Fn(&ClickEvent, &mut Window, &mut App) -> bool + 'static,
    ) -> Self {
        self.inner = self.inner.on_cancel(on_cancel);
        self
    }

    pub fn close_button(mut self, close_button: bool) -> Self {
        self.inner = self.inner.close_button(close_button);
        self
    }

    pub fn margin_top(mut self, margin_top: impl Into<Pixels>) -> Self {
        self.inner = self.inner.margin_top(margin_top);
        self
    }

    pub fn offset_x(mut self, offset: Pixels) -> Self {
        self.inner = self.inner.relative().left(offset);
        self
    }

    pub fn centered(mut self) -> Self {
        self.inner = self.inner.centered();
        self
    }

    pub fn w(mut self, width: impl Into<Pixels>) -> Self {
        self.inner = self.inner.w(width);
        self
    }

    pub fn width(mut self, width: impl Into<Pixels>) -> Self {
        self.inner = self.inner.width(width);
        self
    }

    pub fn max_w(mut self, max_width: impl Into<Pixels>) -> Self {
        self.inner = self.inner.max_w(max_width);
        self
    }

    pub fn overlay(mut self, overlay: bool) -> Self {
        self.inner = self.inner.overlay(overlay);
        self
    }

    pub fn overlay_closable(mut self, overlay_closable: bool) -> Self {
        self.inner = self.inner.overlay_closable(overlay_closable);
        self
    }

    pub fn keyboard(mut self, keyboard: bool) -> Self {
        self.inner = self.inner.keyboard(keyboard);
        self
    }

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
            .bg(crate::rgba(if cx.theme().is_dark() {
                0x0000008C
            } else {
                0x0000004D
            }))
            .opacity(visibility)
    })
}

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
            .shadow(crate::SurfaceLevels::current(cx).float_shadow(cx))
            .rounded(tokens::DIALOG_RADIUS)
            .children(crate::material::grain(tokens::DIALOG_RADIUS, cx));
        build(QuietDialog::new(dialog), window, cx).finish()
    });
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ConfirmationKind {
    Standard,
    Destructive,
}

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
            .when(destructive, |button| {
                button
                    .h(tokens::CONTROL_HEIGHT)
                    .rounded(tokens::CONTROL_RADIUS)
                    .icon(crate::DesignIcon::X)
            })
            .label(cancel.clone())
            .on_click(|_, window, cx| window.close_dialog(cx));
        let confirm_button = if destructive {
            Button::new("quiet-confirmation-action")
                .danger()
                .icon(crate::DesignIcon::Trash)
                .font_weight(tokens::ACTION_WEIGHT)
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
            .shadow(crate::SurfaceLevels::current(cx).float_shadow(cx))
            .rounded(tokens::DIALOG_RADIUS)
            .children(crate::material::grain(tokens::DIALOG_RADIUS, cx))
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
        .bg(cx.theme().button_danger)
        .child(Icon::new(IconName::TriangleAlert).text_color(red))
}

pub fn quiet_popover(
    id: impl Into<ElementId>,
    trigger: Button,
    disabled: bool,
    cx: &App,
    content: impl IntoElement,
) -> AnyElement {
    quiet_popover_at(id, trigger, Anchor::TopLeft, disabled, cx, content)
}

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
