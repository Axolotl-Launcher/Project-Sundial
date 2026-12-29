// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use axlauncher_ui::{Div, FontWeight, SurfaceLevels, kit::base::Link, settings_disclosure};

/// SakuraFrp user dashboard URL.
const NATFRP_USER_URL: &str = "https://www.natfrp.com/user/";

struct ConnectionDialog(Entity<Connections>);

impl Render for ConnectionDialog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        self.0
            .update(cx, |view, cx| view.dialog_content(window, cx))
    }
}

impl Connections {
    fn key_field(&self, busy: bool, cx: &App) -> Div {
        let label = tr(cx, "connections.key");
        v_flex()
            .gap_2()
            .child(key_guide(cx))
            .child(Label::new(label).font_weight(FontWeight::SEMIBOLD))
            .child(
                Input::new(&self.input)
                    .id("sakura-key")
                    .aria_label(label)
                    .w_full()
                    .disabled(busy),
            )
    }

    fn browser_field(
        &self,
        auth: &Authorization,
        expanded: bool,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Div {
        let retry = tr(cx, "connections.reopen");
        let key = "connections.no-redirect";
        let title = tr(cx, key);
        let toggle = button(key, Tone::Plain, cx)
            .debug_selector(move || key.into())
            .w_full()
            .h_8()
            .px_2()
            .toggled(expanded)
            .accessibility_label(title)
            .track_focus(&self.callback_trigger)
            .on_click(cx.listener(|view, _, window, cx| view.toggle_callback(window, cx)));
        let trigger = move |arrow: Icon| {
            toggle.child(
                h_flex()
                    .w_full()
                    .justify_between()
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(title)
                    .child(arrow),
            )
        };
        v_flex()
            .gap_2()
            .child(tr(cx, "connections.browser-help"))
            .child(
                Link::new("shimu-reopen")
                    .href(auth.url().to_owned())
                    .accessibility_label(retry)
                    .open_with(|url, _, _, cx| cx.open_url(url))
                    .text_color(SurfaceLevels::current(cx).accent_text)
                    .hover(|style| style.underline())
                    .cursor_pointer()
                    .child(retry),
            )
            .child(settings_disclosure(
                key,
                expanded,
                trigger,
                |cx| self.callback_field(expanded, cx),
                window,
                cx,
            ))
    }

    fn callback_field(&self, expanded: bool, cx: &App) -> Div {
        let label = tr(cx, "connections.callback");
        v_flex()
            .w_full()
            .px_2()
            .pt_2()
            .pb_1()
            .gap_2()
            .child(
                div()
                    .text_color(cx.theme().muted_foreground)
                    .child(tr(cx, "connections.legacy-help")),
            )
            .child(Label::new(label).font_weight(FontWeight::SEMIBOLD))
            .child(
                Input::new(&self.input)
                    .id("shimu-callback")
                    .aria_label(label)
                    .disabled(!expanded)
                    .w_full(),
            )
    }

    fn toggle_callback(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let Some(Step::Browser { expanded, .. }) = &mut self.step else {
            return;
        };
        *expanded = !*expanded;
        if *expanded {
            self.input.read(cx).focus_handle(cx).focus(window, cx);
        } else {
            self.callback_trigger.focus(window, cx);
        }
        if self.message == Some("connections.invalid-link") {
            self.message = None;
        }
        cx.notify();
    }

    fn dialog_content(&self, window: &mut Window, cx: &mut Context<'_, Self>) -> Div {
        let waiting = matches!(self.step, Some(Step::Browser { .. }));
        let busy = self.pending.is_some() && !waiting;
        let mut body = v_flex().gap_3().text_sm();
        let action = match &self.step {
            Some(Step::Key(_)) => {
                body = body.child(self.key_field(busy, cx));
                Some("connections.verify")
            }
            Some(Step::Browser { auth, expanded }) => {
                body = body.child(self.browser_field(auth, *expanded, window, cx));
                expanded.then_some("connections.use-link")
            }
            Some(Step::Review {
                name,
                replacing,
                restricted,
                ..
            }) => {
                body = body
                    .child(name.clone())
                    .when(*restricted, |b| b.child(tr(cx, "connections.restricted")))
                    .when(*replacing, |b| b.child(tr(cx, "connections.replace")));
                Some("connections.confirm")
            }
            Some(Step::Temporary(_)) => {
                body = body.child(tr(cx, "connections.temporary"));
                Some("connections.once")
            }
            Some(Step::Disconnect(_)) => {
                body = body.child(tr(
                    cx,
                    match self.active {
                        Provider::Shimu => "connections.shimu-revoke",
                        Provider::SakuraFrp => "connections.revoke",
                    },
                ));
                Some("connections.signout")
            }
            None => return body,
        };
        body.debug_selector(move || action.unwrap_or("connections.waiting").into())
            .when_some(self.message, |b, key| {
                b.child(div().text_color(cx.theme().danger).child(tr(cx, key)))
            })
            .child(self.dialog_actions(action, busy, cx))
    }

    fn dialog_actions(
        &self,
        action: Option<&'static str>,
        busy: bool,
        cx: &Context<'_, Self>,
    ) -> Div {
        let actions = h_flex().gap_2().justify_end().flex_wrap().child(
            button("connection-cancel", Tone::Normal, cx)
                .label(tr(cx, "accounts.third-party.cancel"))
                .on_click(cx.listener(|view, _, window, cx| {
                    view.dismiss(window, cx);
                    window.close_dialog(cx)
                })),
        );
        let Some(action) = action else { return actions };
        let displayed = self.step.clone();
        let label = self
            .pending
            .as_ref()
            .filter(|_| busy)
            .map_or(action, |p| p.progress);
        actions.child(
            button("connection-continue", Tone::Primary, cx)
                .label(tr(cx, label))
                .disabled(busy)
                .on_click(
                    cx.listener(move |view, _, window, cx| view.submit(&displayed, window, cx)),
                ),
        )
    }
}

fn key_guide(cx: &App) -> Div {
    let heading = h_flex()
        .gap_2()
        .font_weight(FontWeight::SEMIBOLD)
        .child(
            Icon::new(DesignIcon::BookOpen)
                .size_4()
                .text_color(cx.theme().muted_foreground),
        )
        .child(tr(cx, "connections.guide"));
    let steps = [
        ("connections.panel", "connections.panel-help"),
        ("connections.copy", "connections.copy-help"),
        ("connections.paste", "connections.paste-help"),
    ];
    let count = steps.len();
    let rows = steps.into_iter().enumerate().map(|(index, (title, help))| {
        let last = index + 1 == count;
        let text = v_flex()
            .flex_1()
            .min_w_0()
            .gap_1()
            .when(!last, |column| column.pb_3())
            .child(
                h_flex()
                    .min_h(px(24.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(step_title(title, cx)),
            )
            .child(
                div()
                    .text_color(cx.theme().muted_foreground)
                    .child(tr(cx, help)),
            );
        h_flex()
            .debug_selector(move || title.into())
            .items_stretch()
            .gap_3()
            .child(step_marker(index + 1, last, cx))
            .child(text)
    });
    v_flex()
        .gap_3()
        .pb_2()
        .child(heading)
        .child(v_flex().children(rows))
}

fn step_title(key: &'static str, cx: &App) -> AnyElement {
    let title = tr(cx, key);
    if key != "connections.panel" {
        return title.into_any_element();
    }
    let ring = cx.theme().ring;
    Link::new("sakura-panel")
        .debug_selector(|| "sakura-panel".into())
        .href(NATFRP_USER_URL)
        .accessibility_label(title)
        .open_with(|url, _, _, cx| cx.open_url(url))
        .flex()
        .items_center()
        .gap_1()
        .text_color(SurfaceLevels::current(cx).accent_text)
        .cursor_pointer()
        .hover(|style| style.underline())
        .focus_visible(move |style| style.border_1().border_color(ring))
        .child(title)
        .child(Icon::new(DesignIcon::ExternalLink).size_3())
        .into_any_element()
}

fn step_marker(number: usize, last: bool, cx: &App) -> Div {
    let surface = SurfaceLevels::current(cx);
    let badge = h_flex()
        .size(px(24.))
        .flex_shrink_0()
        .justify_center()
        .rounded_full()
        .bg(surface.accent_soft)
        .text_color(surface.accent_text)
        .font_weight(FontWeight::BOLD)
        .child(number.to_string());
    v_flex()
        .items_center()
        .flex_shrink_0()
        .child(badge)
        .when(!last, |column| {
            column.child(div().flex_1().w(px(1.)).my_1().bg(surface.border))
        })
}

pub(super) struct Show;
impl axlauncher_ui::EventEmitter<Show> for Connections {}

pub(in crate::panel) fn create(
    service: Option<Arc<DesktopAccounts>>,
    events: DesktopEvents,
    window: &mut Window,
    cx: &mut App,
) -> Entity<Connections> {
    let panel = cx.new(|cx| Connections::new(service, events, window, cx));
    window.subscribe(&panel, cx, open).detach();
    panel
}

fn open(owner: Entity<Connections>, _: &Show, window: &mut Window, cx: &mut App) {
    let panel = owner.read(cx);
    let wide = matches!(panel.step, Some(Step::Key(_) | Step::Browser { .. }));
    let title = match panel.active {
        Provider::Shimu => "connections.shimu",
        Provider::SakuraFrp => "connections.sakura",
    };
    let input = matches!(panel.step, Some(Step::Key(_))).then(|| panel.input.clone());
    let content = cx.new(|cx| {
        cx.observe(&owner, |_, _, cx| cx.notify()).detach();
        ConnectionDialog(owner.clone())
    });
    open_quiet_dialog(window, cx, move |dialog, _, cx| {
        let close = owner.clone();
        dialog
            .width(px(if wide { 500. } else { 426. }))
            .title(tr(cx, title))
            .child(content.clone())
            .on_ok(|_, _, _| false)
            .on_close(move |_, window, cx| close.update(cx, |view, cx| view.dismiss(window, cx)))
    });
    let Some(input) = input else { return };
    window.defer(cx, move |window, cx| {
        input.read(cx).focus_handle(cx).focus(window, cx)
    });
}
