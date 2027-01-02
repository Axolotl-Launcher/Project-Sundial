// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use axlauncher_ui::QuietMenuItem;

const TERRACOTTA_RELEASE_URL: &str = "https://github.com/burningtnt/Terracotta/releases/tag/v0.4.2";
const SAKURA_DOWNLOAD_URL: &str = "https://www.natfrp.com/user/download";

impl RoomsPanel {
    pub(super) fn room_file(&self, provider: Provider, cx: &Context<'_, Self>) -> AnyElement {
        if !cfg!(all(windows, target_arch = "x86_64")) {
            return Self::room_note("rooms.platform", cx);
        }
        let (key, hint, path, url) = match provider {
            Provider::Terracotta => (
                "rooms.terra-file",
                "rooms.auto-terra",
                &self.terra,
                TERRACOTTA_RELEASE_URL,
            ),
            Provider::Sakura => (
                "rooms.frpc-file",
                "rooms.auto-frpc",
                &self.frpc,
                SAKURA_DOWNLOAD_URL,
            ),
        };
        let name = path.as_deref().and_then(|p| p.file_name());
        let managed = name.is_none();
        let label = name.map_or_else(
            || tr(cx, hint).to_owned(),
            |n| n.to_string_lossy().into_owned(),
        );
        let trigger = button("room-helper-options", Tone::Plain, cx)
            .debug_selector(|| "room-helper-options".into())
            .rounded_full()
            .icon(DesignIcon::Ellipsis)
            .accessibility_label(tr(cx, "rooms.helper-options"))
            .tooltip(tr(cx, "rooms.helper-options"));
        let root = cx.weak_entity();
        let menu = quiet_dropdown(trigger, Anchor::TopRight, false, move |menu, _, cx| {
            let [automatic, pick] = Self::helper_choices(root.clone(), provider, key, managed, cx);
            let link = QuietMenuItem::new(tr(cx, "rooms.download"))
                .icon(DesignIcon::ExternalLink)
                .on_click(move |_, cx| cx.open_url(url));
            menu.item(automatic).item(pick).item(link)
        });
        h_flex()
            .gap_2()
            .text_sm()
            .text_color(cx.theme().muted_foreground)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .when(!managed, |name| name.truncate())
                    .child(label),
            )
            .child(menu)
            .into_any_element()
    }

    fn helper_choices(
        root: axlauncher_ui::WeakEntity<Self>,
        provider: Provider,
        key: &'static str,
        managed: bool,
        cx: &App,
    ) -> [QuietMenuItem; 2] {
        let automatic = QuietMenuItem::new(tr(cx, "rooms.auto-helper"))
            .subtitle(tr(cx, key))
            .checked(managed)
            .on_click(Self::menu_action(root.clone(), move |v, _, cx| {
                v.set_helper(provider, None, cx);
            }));
        let pick = QuietMenuItem::new(tr(cx, "rooms.pick"))
            .checked(!managed)
            .on_click(Self::menu_action(root, move |panel, _, cx| {
                let pick = axlauncher_ui::choose_file(tr(cx, "rooms.pick"), cx);
                panel.pick_helper(provider, pick, cx)
            }));
        [automatic, pick]
    }

    fn set_helper(
        &mut self,
        provider: Provider,
        path: Option<PathBuf>,
        cx: &mut Context<'_, Self>,
    ) {
        self.helper_choice = None;
        match provider {
            Provider::Terracotta => self.terra = path,
            Provider::Sakura => self.frpc = path,
        }
        self.problem = None;
        cx.notify();
    }
    fn pick_helper(
        &mut self,
        provider: Provider,
        pick: impl Future<Output = Result<Option<PathBuf>, String>> + 'static,
        cx: &mut Context<'_, Self>,
    ) {
        self.helper_choice = Some(cx.spawn(async move |view, cx| {
            let result = pick.await;
            axlauncher_expected_discard::discard_expected(
                view.update(cx, |v, cx| v.accept_helper(provider, result, cx)),
                axlauncher_expected_discard::DiscardReason::EntityGone,
            );
        }));
    }
    fn accept_helper(
        &mut self,
        provider: Provider,
        result: Result<Option<PathBuf>, String>,
        cx: &mut Context<'_, Self>,
    ) {
        self.helper_choice = None;
        match result {
            Ok(Some(path)) => self.set_helper(provider, Some(path), cx),
            Ok(None) => {}
            Err(_) => {
                self.problem = Some(Failure::Helper);
                cx.notify();
            }
        }
    }
}

#[cfg(test)]
#[path = "../../../../../../tests/frontend/app/src/panel/shell/rooms/helper.rs"]
mod tests;
