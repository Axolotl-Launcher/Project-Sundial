// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Launcher preferences with a searchable sidebar and a separate detail viewport.

use super::navigation::{GROUPS, SettingsSection as Section};
use super::{Page, RootView};
use crate::i18n::tr;
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, AnyElement, App, Button, Context, DesignIcon, Div, Entity, FontWeight, Icon,
    InputEvent, InputState, IntoElement, PageLayout, SurfaceLevels, Window, div, h_flex,
    library::{self, Tone, button},
    page_scroll, px, search_input, settings_disclosure, settings_transition, v_flex,
};

impl Section {
    fn title(self) -> &'static str {
        match self {
            Self::General => "settings.general",
            Self::Directories => "settings.directories",
            Self::Connections => "connections.title",
            Self::Runtime => "settings.runtime",
            Self::Network => "settings.network",
        }
    }

    fn icon(self) -> DesignIcon {
        match self {
            Self::General => DesignIcon::Palette,
            Self::Directories => DesignIcon::Folder,
            Self::Connections => DesignIcon::UserRound,
            Self::Runtime => DesignIcon::Coffee,
            Self::Network => DesignIcon::Download,
        }
    }

    fn matches(self, query: &str, cx: &App) -> bool {
        if query.is_empty() {
            return true;
        }
        if self == Self::Connections
            && [
                "account",
                "账户",
                "帳戶",
                "賬戶",
                "sakurafrp",
                "shimu space",
                "拾木空间",
                "拾木空間",
                "樱花内网穿透",
                "櫻花內網穿透",
            ]
            .iter()
            .any(|term| term.contains(query))
        {
            return true;
        }
        let fields: &[&str] = match self {
            Self::General => &[
                "settings.appearance",
                "settings.theme",
                "settings.languages",
                "settings.theme.dark",
                "settings.theme.light",
                "settings.launcher-language.label",
                "settings.game-language.label",
            ],
            Self::Directories => &["settings.workspace.label", "settings.minecraft-roots.title"],
            Self::Connections => &["connections.sakura", "connections.shimu"],
            Self::Runtime => &[
                "instance-settings.runtime",
                "settings.memory.title",
                "settings.memory.configure",
                "settings.memory.editor.maximum",
                "settings.java.add",
                "settings.java.detect",
            ],
            Self::Network => &[
                "settings.downloads.title",
                "settings.downloads.connections",
                "settings.downloads.speed",
                "settings.sources.title",
                "settings.sources.metadata",
                "settings.sources.files",
                "settings.sources.maven",
                "settings.sources.content",
                "settings.sources.doh.label",
                "settings.sources.fallen-proxy.label",
                "settings.sources.mirror",
                "settings.sources.official",
            ],
        };
        std::iter::once(self.title())
            .chain(fields.iter().copied())
            .any(|key| tr(cx, key).to_lowercase().contains(query))
    }
}

impl RootView {
    fn room_connections(&self, cx: &mut Context<'_, Self>) -> AnyElement {
        let back = button("rooms.back", Tone::Normal, cx)
            .label(tr(cx, "rooms.back"))
            .debug_selector(|| "room-return".into())
            .on_click(cx.listener(|v, _, window, cx| {
                v.navigation.return_to_rooms = false;
                v.select_page(Page::Rooms, window, cx);
            }));
        v_flex()
            .gap_3()
            .child(self.accounts.read(cx).connections())
            .when(self.navigation.return_to_rooms, |col| {
                col.child(h_flex().child(back))
            })
            .into_any_element()
    }

    pub(in crate::panel) fn new_settings_search(
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Entity<InputState> {
        let search =
            cx.new(|cx| InputState::new(window, cx).placeholder(tr(cx, "settings.search")));
        cx.subscribe(&search, Self::settings_search_changed)
            .detach();
        search
    }

    pub(super) fn reveal_setting(
        &mut self,
        section: Section,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.settings_search
            .update(cx, |input, cx| input.set_value("", window, cx));
        let nav = &mut self.navigation.settings;
        nav.current = section;
        if let Some(index) = GROUPS
            .iter()
            .position(|(_, sections)| sections.contains(&section))
        {
            nav.collapsed[index] = false;
        }
    }

    fn settings_search_changed(
        &mut self,
        _: Entity<InputState>,
        event: &InputEvent,
        cx: &mut Context<'_, Self>,
    ) {
        if matches!(event, InputEvent::Change) {
            cx.notify();
        }
    }

    pub(super) fn settings_page(&self, window: &mut Window, cx: &mut Context<'_, Self>) -> Div {
        let layout = PageLayout::new(window);
        let gap = px(14.);
        let width = (layout.content_width() - gap) * 0.3;
        let nav = &self.navigation.settings;
        let query = self.settings_search.read(cx).value().trim().to_lowercase();
        let matches = GROUPS
            .into_iter()
            .flat_map(|(_, sections)| sections.iter().copied())
            .filter(|section| section.matches(&query, cx))
            .collect::<Vec<_>>();
        let current = matches
            .iter()
            .find(|&&s| s == nav.current)
            .or_else(|| matches.first())
            .copied();
        let list = self.settings_links(&matches, current, query.is_empty(), window, cx);
        let search = search_input(&self.settings_search, true, false, cx)
            .id("settings-search")
            .aria_label(tr(cx, "settings.search"))
            .cleanable(true);
        let sidebar = v_flex()
            .debug_selector(|| "settings-sidebar".into())
            .w(width)
            .min_w(px(174.))
            .flex_shrink_0()
            .my_4()
            .rounded(cx.theme().radius_lg)
            .bg(SurfaceLevels::current(cx).plate)
            .shadow(axlauncher_ui::panel_shadow(cx))
            .child(div().px_3().pt_3().child(search))
            .child(page_scroll("settings-categories", list))
            .child(library::settings_version(
                crate::DISPLAY_NAME,
                env!("CARGO_PKG_VERSION"),
                nav.os_version.as_deref(),
                cx,
            ));
        h_flex()
            .size_full()
            .items_stretch()
            .pl(layout.inset())
            .gap(gap)
            .child(sidebar)
            .child(match current {
                Some(section) => self.settings_details(section, layout, window, cx),
                None => v_flex()
                    .flex_1()
                    .items_center()
                    .justify_center()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child(tr(cx, "settings.no-results")),
            })
    }

    fn settings_links(
        &self,
        matches: &[Section],
        current: Option<Section>,
        grouped: bool,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Div {
        let mut list = v_flex().gap_1().p_2();
        let link = |s, cx: &Context<'_, Self>| self.settings_link(s, current == Some(s), cx);
        if !grouped {
            return list.children(matches.iter().map(|&s| link(s, cx)));
        }
        for (ix, (key, sections)) in GROUPS.into_iter().enumerate() {
            let expanded = !self.navigation.settings.collapsed[ix];
            let buttons = sections
                .iter()
                .copied()
                .map(|s| link(s, cx).tab_stop(expanded));
            let links = v_flex().w_full().gap_1().pt_1().children(buttons);
            let toggle = self.settings_group_toggle(key, ix, cx);
            list = list.child(settings_disclosure(
                key,
                expanded,
                toggle,
                |_| links,
                window,
                cx,
            ));
        }
        list
    }

    fn settings_group_toggle(
        &self,
        key: &'static str,
        ix: usize,
        cx: &Context<'_, Self>,
    ) -> impl FnOnce(Icon) -> Button + use<> {
        let collapsed = self.navigation.settings.collapsed[ix];
        let label = tr(cx, key);
        let toggle = button(key, Tone::Plain, cx)
            .w_full()
            .h_8()
            .px_2()
            .toggled(!collapsed)
            .accessibility_label(label)
            .on_click(cx.listener(move |view, _, _, cx| {
                view.navigation.settings.collapsed[ix] = !collapsed;
                cx.notify();
            }));
        move |arrow| {
            toggle.child(
                h_flex()
                    .w_full()
                    .justify_between()
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(label)
                    .child(arrow),
            )
        }
    }

    fn settings_link(&self, section: Section, active: bool, cx: &Context<'_, Self>) -> Button {
        let key = section.title();
        let id = if section == Section::Runtime {
            "instance-settings.runtime"
        } else {
            key
        };
        let colors = SurfaceLevels::current(cx);
        let label = tr(cx, key);
        button(id, Tone::Plain, cx)
            .w_full()
            .px_0()
            .h_auto()
            .min_h_9()
            .toggled(active)
            .accessibility_label(label)
            .debug_selector(move || id.into())
            .when(active, |b| b.bg(cx.theme().sidebar_accent))
            .child(
                h_flex()
                    .w_full()
                    .gap_2()
                    .py_1()
                    .pr_2()
                    .text_sm()
                    .text_color(cx.theme().foreground)
                    .when(active, |row| {
                        row.text_color(colors.accent_text)
                            .font_weight(FontWeight::SEMIBOLD)
                    })
                    .child(
                        div()
                            .w(px(3.))
                            .h_4()
                            .rounded_full()
                            .when(active, |d| d.bg(cx.theme().primary)),
                    )
                    .child(Icon::new(section.icon()).size_4().flex_shrink_0())
                    .child(div().min_w_0().flex_1().whitespace_normal().child(label)),
            )
            .on_click(cx.listener(move |view, _, _, cx| {
                view.navigation.settings.current = section;
                cx.notify();
            }))
    }

    fn settings_details(
        &self,
        section: Section,
        layout: PageLayout,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Div {
        let content = v_flex()
            .pr(layout.inset())
            .pb_4()
            .child(self.settings_content(section, cx));
        let index = section as usize;
        let body = v_flex()
            .flex_1()
            .min_h_0()
            .debug_selector(|| "settings-body".into())
            .child(page_scroll(("settings-scroll", index), content));
        let titles = GROUPS
            .into_iter()
            .flat_map(|(_, sections)| sections.iter())
            .map(|s| (s.icon(), tr(cx, s.title())))
            .collect::<Vec<_>>();
        let (title, body) =
            settings_transition(layout, titles.into_iter(), index, body, window, cx);
        let heading = h_flex()
            .debug_selector(|| "settings-heading".into())
            .flex_shrink_0()
            .mr(layout.inset())
            .child(title);
        v_flex()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .pt_4()
            .gap_3()
            .child(heading)
            .child(v_flex().flex_1().min_h_0().overflow_hidden().child(body))
    }

    fn settings_content(&self, section: Section, cx: &mut Context<'_, Self>) -> AnyElement {
        match section {
            Section::General => self.render_environment(cx),
            Section::Directories => self.render_directories(cx),
            Section::Connections => self.room_connections(cx),
            Section::Runtime => v_flex()
                .gap_3()
                .child(self.render_memory(cx))
                .child(self.java.clone())
                .into_any_element(),
            Section::Network => v_flex()
                .gap_3()
                .child(self.render_download_limits(cx))
                .child(self.render_service_sources(cx))
                .into_any_element(),
        }
    }
}
