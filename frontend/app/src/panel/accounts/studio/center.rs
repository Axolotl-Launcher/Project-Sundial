// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! A stable stage and account picker shared by all three sections.
use super::super::players::{account_kind, account_label};
use super::AccountsPanel;
use crate::i18n::tr;
use axlauncher_core::desktop::accounts::AccountKey;
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, Anchor, AnyElement, Context, DesignIcon, Div, Icon, IntoElement, PageLayout,
    QuietMenuItem, Render, ScrollableElement, Window, div, h_flex, img,
    library::{self, Tone},
    motion, px, quiet_dropdown, v_flex,
};

#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub(super) enum Section {
    #[default]
    Skins,
    Armor,
    Accounts,
}

impl Render for AccountsPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let layout = PageLayout::new(window);
        let inset = layout.inset();
        let tools = h_flex().justify_end().gap_2().child(self.picker(cx));
        let title = layout.header(tr(cx, "navigation.accounts"), tools, cx);
        let section = self.appearance.section;
        let mut content = v_flex().flex_1().min_h_0();
        if section == Section::Skins {
            content = content.children(self.skin_header(inset, cx));
        }
        content = content.child(self.section_body(layout, cx));
        if section == Section::Skins {
            content = content.children(self.skin_actions(inset, cx));
        }
        let panel = v_flex()
            .flex_1()
            .min_w_0()
            .h_full()
            .gap_3()
            .child(self.sections(layout, cx))
            .when_some(self.error.clone(), |panel, error| {
                panel.child(
                    div()
                        .pr(inset)
                        .text_sm()
                        .text_color(cx.theme().danger)
                        .child(error),
                )
            })
            .child(motion::slide_section(
                content,
                "account-section",
                section as usize,
            ));
        let stage = self.player_column(layout);
        v_flex().size_full().min_h_0().child(title).child(
            h_flex()
                .flex_1()
                .w_full()
                .min_h_0()
                .items_start()
                .pl(inset)
                .gap_4()
                .child(stage)
                .child(panel),
        )
    }
}

pub(super) fn stage_width(layout: PageLayout) -> axlauncher_ui::Pixels {
    (layout.content_width() * 0.39).min(px(580.))
}

impl AccountsPanel {
    fn section_body(&self, layout: PageLayout, cx: &Context<'_, Self>) -> AnyElement {
        let inset = layout.inset();
        let section = self.appearance.section;
        let body = match section {
            Section::Skins => self
                .gallery(layout.content_width() - stage_width(layout), cx)
                .children(self.cape_options(cx)),
            Section::Armor => self.armor_options(cx),
            Section::Accounts => self.management(self.head(), cx),
        };
        let scroll_id = match section {
            Section::Skins => "skins",
            Section::Armor => "armor",
            Section::Accounts => self.management_step().scroll_id(),
        };
        let scrolling = v_flex()
            .id(scroll_id)
            .debug_selector(move || scroll_id.into())
            .flex_1()
            .min_h_0()
            .overflow_y_scrollbar()
            .child(
                v_flex()
                    .w_full()
                    .pr(inset)
                    .when(section == Section::Accounts, |body| body.pl_1().pt_1())
                    .pb_4()
                    .flex_shrink_0()
                    .child(body),
            );
        if section == Section::Accounts {
            motion::slide_pane(
                v_flex().flex_1().min_h_0().child(scrolling),
                "manage-players",
                self.management_step() as usize,
            )
            .into_any_element()
        } else {
            scrolling.into_any_element()
        }
    }

    pub(in crate::panel) fn manage(&mut self, cx: &mut Context<'_, Self>) {
        self.section(Section::Accounts, cx);
    }

    fn section(&mut self, section: Section, cx: &mut Context<'_, Self>) {
        self.appearance.section = section;
        if section == Section::Skins {
            self.load_capes(cx);
        }
        cx.notify();
    }

    fn player_column(&self, layout: PageLayout) -> Div {
        v_flex()
            .h_full()
            .pb_4()
            .flex_shrink_0()
            .w(stage_width(layout))
            .child(
                v_flex()
                    .flex_1()
                    .min_h_0()
                    .child(self.appearance.studio.clone()),
            )
    }

    fn sections(&self, layout: PageLayout, cx: &Context<'_, Self>) -> Div {
        let mut row = h_flex()
            .pr(layout.inset())
            .gap_1()
            .flex_wrap()
            .flex_shrink_0();
        let tabs = [
            (Section::Skins, "studio.library", DesignIcon::Shirt),
            (Section::Armor, "studio.trims", DesignIcon::Shield),
            (Section::Accounts, "studio.manage", DesignIcon::Users),
        ];
        for (section, key, icon) in tabs {
            let active = section == self.appearance.section;
            let tone = section_tone(active);
            let tab = library::button(key, tone, cx)
                .toggled(active)
                .label(tr(cx, key))
                .px_2()
                .debug_selector(move || key.into())
                .when(layout.content_width() > px(810.), |b| b.icon(icon))
                .on_click(cx.listener(move |panel, _, _, cx| panel.section(section, cx)));
            row = row.child(tab);
        }
        row
    }

    fn picker(&self, cx: &Context<'_, Self>) -> AnyElement {
        let Some(snapshot) = &self.snapshot else {
            return self.loading(cx);
        };
        let selected = snapshot.selected_key();
        let items = snapshot
            .iter()
            .map(|account| {
                let key = AccountKey::new(snapshot.launcher(), account.id());
                let label = account_label(account, snapshot.persistence(account.id()), cx);
                (key, label)
            })
            .chain(snapshot.other_players().map(|(key, name)| {
                let kind = account_kind(key.id(), cx);
                (key, format!("{name} · {kind}"))
            }))
            .collect::<Vec<_>>();
        let empty = items.is_empty();
        if empty && self.appearance.section == Section::Accounts {
            return div().into_any_element();
        }
        if empty {
            return library::button("account-add", Tone::Normal, cx)
                .icon(DesignIcon::UserPlus)
                .label(tr(cx, "accounts.offline.add"))
                .on_click(cx.listener(|panel, _, _, cx| panel.manage(cx)))
                .into_any_element();
        }
        let label = self
            .selected()
            .map_or(tr(cx, "studio.switch"), |account| account.name())
            .to_owned();
        let trigger = library::button("switch-account", Tone::Subtle, cx)
            .debug_selector(|| "switch-account".into())
            .accessibility_label(tr(cx, "studio.switch"))
            .child(
                h_flex()
                    .gap_2()
                    .min_w_0()
                    .when_some(self.head(), |row, head| {
                        row.child(img(head).size(px(24.)).rounded_sm())
                    })
                    .child(div().max_w(px(156.)).truncate().child(label))
                    .child(Icon::new(DesignIcon::ChevronDown).size(px(16.))),
            );
        let panel = cx.weak_entity();
        quiet_dropdown(
            trigger,
            Anchor::TopRight,
            self.controls_disabled(),
            move |menu, _, _| Self::switch_menu(menu, &items, selected, &panel),
        )
    }

    fn loading(&self, cx: &Context<'_, Self>) -> AnyElement {
        let text = if self.working {
            tr(cx, "accounts.status.loading")
        } else {
            ""
        };
        div()
            .text_sm()
            .text_color(cx.theme().muted_foreground)
            .child(text)
            .into_any_element()
    }

    fn switch_menu(
        mut menu: axlauncher_ui::QuietMenu,
        items: &[(AccountKey, String)],
        selected: Option<AccountKey>,
        panel: &axlauncher_ui::WeakEntity<Self>,
    ) -> axlauncher_ui::QuietMenu {
        menu = menu.min_w(px(230.)).scrollable(true);
        for (key, label) in items {
            menu = menu.item(Self::switch_item(
                *key,
                label,
                Some(*key) == selected,
                panel.clone(),
            ));
        }
        menu
    }

    fn switch_item(
        key: AccountKey,
        label: &str,
        selected: bool,
        panel: axlauncher_ui::WeakEntity<Self>,
    ) -> QuietMenuItem {
        QuietMenuItem::new(label.to_owned())
            .checked(selected)
            .disabled(selected)
            .on_click(move |_, cx| {
                panel
                    .update(cx, |panel, cx| panel.switch_player(key, cx))
                    .unwrap_or_else(|error| tracing::debug!(%error,"Account center closed"));
            })
    }
}

fn section_tone(active: bool) -> Tone {
    if active { Tone::Strong } else { Tone::Plain }
}
