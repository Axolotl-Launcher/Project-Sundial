// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

struct ConnectionDialog(Entity<Connections>);

impl Render for ConnectionDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        self.0.update(cx, |view, cx| view.dialog_content(cx))
    }
}

impl Connections {
    fn key_field(&self, busy: bool, cx: &App) -> axlauncher_ui::Div {
        let label = tr(cx, "connections.key");
        v_flex()
            .gap_2()
            .child(Label::new(label))
            .child(
                Input::new(&self.input)
                    .id("sakura-key")
                    .aria_label(label)
                    .w_full()
                    .disabled(busy),
            )
            .child(panel_link(cx))
    }
    fn dialog_content(&self, cx: &mut Context<'_, Self>) -> axlauncher_ui::Div {
        let busy = self.pending.is_some();
        let displayed = self.step.clone();
        let mut body = v_flex().gap_3().text_sm();
        let action = match &self.step {
            Some(Step::Key(_)) => {
                body = body.child(self.key_field(busy, cx));
                "connections.verify"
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
                body = body.child(tr(cx, "connections.revoke"));
                "connections.signout"
            }
            None => return body,
        };
        body.debug_selector(move || action.into())
            .when_some(self.message, |b, key| {
                b.child(div().text_color(cx.theme().danger).child(tr(cx, key)))
            })
            .child(
                h_flex()
                    .gap_2()
                    .justify_end()
                    .flex_wrap()
                    .child(
                        button("sakura-cancel", Tone::Normal, cx)
                            .label(tr(cx, "accounts.third-party.cancel"))
                            .on_click(cx.listener(|view, _, window, cx| {
                                view.dismiss(window, cx);
                                window.close_dialog(cx)
                            })),
                    )
                    .child(
                        button("sakura-continue", Tone::Primary, cx)
                            .label(tr(cx, self.pending.as_ref().map_or(action, |p| p.progress)))
                            .disabled(busy)
                            .on_click(cx.listener(move |view, _, window, cx| {
                                view.submit(&displayed, window, cx)
                            })),
                    ),
            )
    }
}

fn panel_link(cx: &App) -> axlauncher_ui::Button {
    button("sakura-panel", Tone::Plain, cx)
        .label(tr(cx, "connections.panel"))
        .on_click(|_, _, cx| cx.open_url(PANEL))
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
    let focus = matches!(panel.step, Some(Step::Key(_)));
    let input = panel.input.clone();
    let content = cx.new(|cx| {
        cx.observe(&owner, |_, _, cx| cx.notify()).detach();
        ConnectionDialog(owner.clone())
    });
    open_quiet_dialog(window, cx, move |dialog, _, cx| {
        let close = owner.clone();
        dialog
            .width(px(426.))
            .title(tr(cx, "connections.sakura"))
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

impl Connections {
    pub(super) fn menu(
        mut menu: axlauncher_ui::QuietMenu,
        view: &axlauncher_ui::WeakEntity<Self>,
        id: ConnectionId,
        cx: &App,
    ) -> axlauncher_ui::QuietMenu {
        for key in [
            "connections.check",
            "connections.reconnect",
            "connections.website",
            "connections.disconnect",
        ] {
            menu = menu.item(Self::action_item(view.clone(), id, key, cx));
        }
        menu
    }

    fn action_item(
        view: axlauncher_ui::WeakEntity<Self>,
        id: ConnectionId,
        key: &'static str,
        cx: &App,
    ) -> QuietMenuItem {
        QuietMenuItem::new(tr(cx, key)).on_click(move |window, cx| {
            view.update(cx, |view, cx| view.choose(key, id, window, cx))
                .ok();
        })
    }
}
