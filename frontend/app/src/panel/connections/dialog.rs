// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use axlauncher_ui::{Div, FontWeight, SurfaceLevels, kit::base::Link};

struct ConnectionDialog(Entity<Connections>);

impl Render for ConnectionDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        self.0.update(cx, |view, cx| view.dialog_content(cx))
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
    fn browser_field(&self, auth: &Authorization, cx: &App) -> Div {
        let label = tr(cx, "connections.callback");
        let retry = tr(cx, "connections.reopen");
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
            .child(
                div()
                    .mt_2()
                    .text_color(cx.theme().muted_foreground)
                    .child(tr(cx, "connections.legacy-help")),
            )
            .child(Label::new(label).font_weight(FontWeight::SEMIBOLD))
            .child(
                Input::new(&self.input)
                    .id("shimu-callback")
                    .aria_label(label)
                    .w_full(),
            )
    }

    fn dialog_content(&self, cx: &mut Context<'_, Self>) -> Div {
        let waiting = matches!(self.step, Some(Step::Browser(_)));
        let busy = self.pending.is_some() && !waiting;
        let mut body = v_flex().gap_3().text_sm();
        let action = match &self.step {
            Some(Step::Key(_)) => {
                body = body.child(self.key_field(busy, cx));
                "connections.verify"
            }
            Some(Step::Browser(auth)) => {
                body = body.child(self.browser_field(auth, cx));
                "connections.use-link"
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
                "connections.confirm"
            }
            Some(Step::Temporary(_)) => {
                body = body.child(tr(cx, "connections.temporary"));
                "connections.once"
            }
            Some(Step::Disconnect(_)) => {
                body = body.child(tr(
                    cx,
                    match self.active {
                        Provider::Shimu => "connections.shimu-revoke",
                        Provider::SakuraFrp => "connections.revoke",
                    },
                ));
                "connections.signout"
            }
            None => return body,
        };
        body.debug_selector(move || action.into())
            .when_some(self.message, |b, key| {
                b.child(div().text_color(cx.theme().danger).child(tr(cx, key)))
            })
            .child(self.dialog_actions(action, busy, cx))
    }

    fn dialog_actions(&self, action: &'static str, busy: bool, cx: &Context<'_, Self>) -> Div {
        let displayed = self.step.clone();
        let label = self
            .pending
            .as_ref()
            .filter(|_| busy)
            .map_or(action, |p| p.progress);
        h_flex()
            .gap_2()
            .justify_end()
            .flex_wrap()
            .child(
                button("connection-cancel", Tone::Normal, cx)
                    .label(tr(cx, "accounts.third-party.cancel"))
                    .on_click(cx.listener(|view, _, window, cx| {
                        view.dismiss(window, cx);
                        window.close_dialog(cx)
                    })),
            )
            .child(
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
        .href("https://www.natfrp.com/user/")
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
    let focus = matches!(panel.step, Some(Step::Key(_) | Step::Browser(_)));
    let title = match panel.active {
        Provider::Shimu => "connections.shimu",
        Provider::SakuraFrp => "connections.sakura",
    };
    let input = panel.input.clone();
    let content = cx.new(|cx| {
        cx.observe(&owner, |_, _, cx| cx.notify()).detach();
        ConnectionDialog(owner.clone())
    });
    open_quiet_dialog(window, cx, move |dialog, _, cx| {
        let close = owner.clone();
        dialog
            .width(px(if focus { 500. } else { 426. }))
            .title(tr(cx, title))
            .child(content.clone())
            .on_ok(|_, _, _| false)
            .on_close(move |_, window, cx| close.update(cx, |view, cx| view.dismiss(window, cx)))
    });
    if !focus {
        return;
    }
    window.defer(cx, move |window, cx| {
        input.read(cx).focus_handle(cx).focus(window, cx)
    });
}
