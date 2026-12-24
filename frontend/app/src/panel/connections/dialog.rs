// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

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
        body.when_some(self.message, |b, key| {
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
                        .label(tr(cx, self.pending.as_ref().map_or(action, |p| p.1)))
                        .disabled(busy)
                        .on_click(cx.listener(|view, _, window, cx| view.submit(window, cx))),
                ),
        )
    }
}

fn panel_link(cx: &App) -> axlauncher_ui::Button {
    button("sakura-panel", Tone::Plain, cx)
        .label(tr(cx, "connections.panel"))
        .on_click(|_, _, cx| cx.open_url(PANEL))
}

impl Connections {
    pub(super) fn open(
        input: Entity<InputState>,
        focus: bool,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let owner = cx.entity();
        open_quiet_dialog(window, cx, move |dialog, _, cx| {
            let submit = owner.clone();
            let close = owner.clone();
            dialog
                .width(px(426.))
                .title(tr(cx, "connections.sakura"))
                .child(owner.update(cx, |view, cx| view.dialog_content(cx)))
                .on_ok(move |_, window, cx| Self::on_confirm(&submit, window, cx))
                .on_close(move |_, window, cx| Self::on_dismiss(&close, window, cx))
        });
        if !focus {
            return;
        }
        window.defer(cx, move |window, cx| {
            input.read(cx).focus_handle(cx).focus(window, cx)
        });
    }

    fn on_dismiss(owner: &Entity<Self>, window: &mut Window, cx: &mut App) {
        owner.update(cx, |view, cx| view.dismiss(window, cx));
    }

    fn on_confirm(owner: &Entity<Self>, window: &mut Window, cx: &mut App) -> bool {
        owner.update(cx, |view, cx| view.submit(window, cx));
        false
    }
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
