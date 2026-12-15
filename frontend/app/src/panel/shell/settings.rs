// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Keep the category strip in place while the preference groups scroll.
use super::{RootView, navigation::SettingsSection as Section};
use crate::i18n::tr;
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    AnyElement, Context, DesignIcon, Div, IntoElement, PageLayout, ScrollableElement, Window, div,
    h_flex,
    library::{Tone, button},
    motion, px, v_flex,
};

const TABS: [(Section, DesignIcon, &str); 4] = [
    (
        Section::General,
        DesignIcon::SlidersHorizontal,
        "settings.general",
    ),
    (
        Section::Runtime,
        DesignIcon::Cpu,
        "instance-settings.runtime",
    ),
    (
        Section::Directories,
        DesignIcon::Folder,
        "settings.directories",
    ),
    (Section::Network, DesignIcon::Globe, "settings.network"),
];

impl RootView {
    pub(super) fn settings_page(&self, window: &Window, cx: &mut Context<'_, Self>) -> Div {
        let layout = PageLayout::new(window);
        let compact = window.viewport_size().width < px(840.);
        let current = self.navigation.settings;
        let mut tabs = h_flex().w_full().gap_1().flex_shrink_0();
        for (section, icon, key) in TABS {
            let active = section == current;
            let tone = section_tone(active);
            let tab = button(key, tone, cx)
                .toggled(active)
                .label(tr(cx, key))
                .when(!compact, |b| b.icon(icon))
                .debug_selector(move || key.into())
                .on_click(cx.listener(move |view, _, _, cx| view.show_preferences(section, cx)));
            tabs = tabs.child(tab);
        }
        let index = current as usize;
        let body = v_flex()
            .id(("settings-scroll", index))
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_y_scrollbar()
            .child(
                layout.body().child(
                    v_flex()
                        .w_full()
                        .max_w(px(1080.))
                        .mx_auto()
                        .gap_3()
                        .flex_shrink_0()
                        .child(self.settings_content(cx)),
                ),
            );
        v_flex()
            .flex_1()
            .min_h_0()
            .gap_3()
            .child(
                div()
                    .px(layout.inset())
                    .child(div().max_w(px(1080.)).mx_auto().child(tabs)),
            )
            .child(motion::slide_section(
                v_flex().flex_1().min_h_0().child(body),
                "settings-section",
                index,
            ))
    }

    fn show_preferences(&mut self, section: Section, cx: &mut Context<'_, Self>) {
        self.navigation.settings = section;
        cx.notify();
    }

    fn settings_content(&self, cx: &mut Context<'_, Self>) -> AnyElement {
        match self.navigation.settings {
            Section::General => self.render_environment(cx),
            Section::Directories => self.render_directories(cx),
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

fn section_tone(selected: bool) -> Tone {
    if selected { Tone::Subtle } else { Tone::Plain }
}
