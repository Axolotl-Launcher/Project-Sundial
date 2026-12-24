// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

impl RootView {
    pub(super) fn room_file(&self, provider: Provider, cx: &Context<'_, Self>) -> AnyElement {
        if !cfg!(all(windows, target_arch = "x86_64")) {
            return Self::room_note("rooms.platform", cx);
        }
        let (key, path, url) = match provider {
            Provider::Terracotta => (
                "rooms.terra-file",
                &self.rooms.terra,
                "https://github.com/burningtnt/Terracotta/releases/tag/v0.4.2",
            ),
            Provider::Sakura => (
                "rooms.frpc-file",
                &self.rooms.frpc,
                "https://www.natfrp.com/user/download",
            ),
        };
        let label = if path.is_some() {
            "rooms.replace"
        } else {
            "rooms.pick"
        };
        let pick = Self::room_action(label, false, cx)
            .icon(DesignIcon::FolderOpen)
            .on_click(cx.listener(move |_, _, _, cx| Self::pick_helper(provider, cx)));
        let link = button("rooms.download", Tone::Plain, cx)
            .label(tr(cx, "rooms.download"))
            .icon(DesignIcon::ExternalLink)
            .on_click(move |_, _, cx| cx.open_url(url));
        v_flex()
            .gap_2()
            .text_sm()
            .child(tr(cx, key))
            .when_some(path.as_deref().and_then(|p| p.file_name()), |col, name| {
                col.child(
                    h_flex()
                        .gap_1()
                        .text_color(cx.theme().muted_foreground)
                        .child(Icon::new(DesignIcon::File).size_4())
                        .child(
                            div()
                                .min_w_0()
                                .truncate()
                                .child(name.to_string_lossy().into_owned()),
                        ),
                )
            })
            .child(h_flex().flex_wrap().gap_2().child(pick).child(link))
            .into_any_element()
    }
    fn pick_helper(provider: Provider, cx: &mut Context<'_, Self>) {
        let pick = axlauncher_ui::choose_file(tr(cx, "rooms.pick"), cx);
        cx.spawn(async move |view, cx| {
            let result = pick.await;
            view.update(cx, |v, cx| v.accept_helper(provider, result, cx))
                .ok();
        })
        .detach();
    }
    fn accept_helper(
        &mut self,
        provider: Provider,
        result: Result<Option<PathBuf>, String>,
        cx: &mut Context<'_, Self>,
    ) {
        cx.notify();
        match result {
            Ok(Some(path)) if provider == Provider::Terracotta => self.rooms.terra = Some(path),
            Ok(Some(path)) => self.rooms.frpc = Some(path),
            Ok(None) => return,
            Err(_) => {
                self.rooms.problem = Some(Failure::Helper);
                return;
            }
        }
        self.rooms.problem = None;
    }
}
