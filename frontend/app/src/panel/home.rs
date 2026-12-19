// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Home scrolls through three sections: the instance, its information and the news.

use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, AnyElement, Context, DesignIcon, Div, Icon, IntoElement, Pixels, ScrollHandle,
    SurfaceLevels, Task, Window, div, h_flex, px, v_flex,
};

use crate::i18n::tr;

use super::RootView;

mod hero;
mod info;
mod launch;
mod news;
mod quick;
mod recent;
mod scroll;
mod servers;
mod stats;
mod sticky;
mod widgets;

/// The page's content inset on either side.
const INSET: Pixels = px(72.);
const INSET_COMPACT: Pixels = px(28.);
const COMPACT_WIDTH: Pixels = px(1000.);
const SWITCHER_END: Pixels = px(14.);
const NAME_TEXT_MIN: Pixels = px(30.);
const NAME_TEXT_MAX: Pixels = px(56.);
const SWITCHER_CELL: Pixels = px(42.);

/// One of Home's three stacked sections, in scrolling order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Section {
    Instance,
    Info,
    News,
}

impl Section {
    const ALL: [Self; 3] = [Self::Instance, Self::Info, Self::News];

    fn label(self) -> &'static str {
        match self {
            Self::Instance => "home.section.instance",
            Self::Info => "home.section.info",
            Self::News => "home.section.news",
        }
    }

    fn icon(self) -> DesignIcon {
        match self {
            Self::Instance => DesignIcon::Boxes,
            Self::Info => DesignIcon::LayoutGrid,
            Self::News => DesignIcon::Newspaper,
        }
    }
}

/// Scroll position and the glide between sections.
pub(super) struct HomeState {
    news: news::Feed,
    pub(in crate::panel) installing: std::collections::HashSet<std::path::PathBuf>,
    failed_installs: std::collections::HashSet<std::path::PathBuf>,
    quick: quick::Quick,
    widgets: widgets::Layout,
    stats: stats::Stats,
    scroll: ScrollHandle,
    glide: Option<Task<()>>,
}

impl HomeState {
    pub(super) fn new(cx: &mut axlauncher_ui::App) -> Self {
        Self {
            news: news::Feed::new(cx),
            installing: std::collections::HashSet::new(),
            failed_installs: std::collections::HashSet::new(),
            quick: quick::Quick::default(),
            widgets: widgets::Layout::default(),
            stats: stats::Stats::default(),
            glide: None,
            scroll: ScrollHandle::new(),
        }
    }
}

/// Where the sections sit for the current window size.
#[derive(Clone, Copy)]
struct Geometry {
    /// Height of the page area, which is also the height of the first section.
    page: Pixels,
    inset: Pixels,
    /// Size of the instance name, which shrinks with the window.
    name: Pixels,
}

impl Geometry {
    fn new(window: &Window) -> Self {
        let size = window.viewport_size();
        let inset = if size.width < COMPACT_WIDTH {
            INSET_COMPACT
        } else {
            INSET
        };
        Self {
            page: (size.height - super::shell::TITLE_BAR).max(px(480.)),
            inset,
            name: (size.width * 0.037).clamp(NAME_TEXT_MIN, NAME_TEXT_MAX),
        }
    }
}

impl RootView {
    /// Lays the three sections out in one scroll area under the pinned bar and switcher.
    pub(super) fn render_home(
        &mut self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let geometry = Geometry::new(window);
        let progress = self.home_progress(geometry);
        let sections = v_flex()
            .id("home-scroll")
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&self.home.scroll)
            .on_scroll(cx.listener(move |view, event, window, cx| {
                view.home_wheel(event, geometry, window, cx);
            }))
            .child(self.home_hero(geometry, progress, window, cx))
            .child(self.home_info(geometry, window, cx))
            .child(self.home_news(geometry, window, cx));
        div()
            .relative()
            .size_full()
            .overflow_hidden()
            .child(sections)
            .children(self.home_sticky(geometry, progress, window, cx))
            .child(self.home_switcher(geometry, cx))
            .into_any_element()
    }

    fn switcher_cell(
        &self,
        section: Section,
        active: bool,
        geometry: Geometry,
        cx: &Context<'_, Self>,
    ) -> axlauncher_ui::Stateful<Div> {
        let (fill, text) = if active {
            (
                SurfaceLevels::current(cx).accent_soft,
                cx.theme().foreground,
            )
        } else {
            (
                axlauncher_ui::transparent_black(),
                cx.theme().muted_foreground,
            )
        };
        h_flex()
            .id(section.label())
            .debug_selector(move || section.label().into())
            .size(SWITCHER_CELL)
            .justify_center()
            .rounded_full()
            .cursor_pointer()
            .bg(fill)
            .text_color(text)
            .hover(|style| style.text_color(cx.theme().foreground))
            .child(Icon::new(section.icon()).size(px(19.)))
            .on_click(cx.listener(move |view, _, _, cx| view.home_glide_to(section, geometry, cx)))
    }

    /// The floating column that names the current section and jumps between them.
    fn home_switcher(&self, geometry: Geometry, cx: &Context<'_, Self>) -> Div {
        let current = self.home_section(geometry);
        let surfaces = SurfaceLevels::current(cx);
        let mut column = v_flex()
            .p_1()
            .gap_1()
            .rounded_full()
            .bg(surfaces.card)
            .border_1()
            .border_color(surfaces.border)
            .shadow(surfaces.float_shadow(cx));
        for section in Section::ALL {
            column = column.child(self.switcher_cell(section, section == current, geometry, cx));
        }
        let label = div()
            .px_3()
            .py_1()
            .rounded(px(9.))
            .bg(surfaces.card)
            .border_1()
            .border_color(surfaces.border)
            .text_sm()
            .child(tr(cx, current.label()));
        // The label sits beside the active cell, so it shares that cell's row.
        let row = Section::ALL
            .iter()
            .position(|section| *section == current)
            .unwrap_or_default();
        let offset = (SWITCHER_CELL + px(4.)) * row as f32 + px(4.) + px(7.);
        h_flex()
            .absolute()
            .right(SWITCHER_END)
            .top_0()
            .bottom_0()
            .items_center()
            .child(
                h_flex()
                    .items_start()
                    .gap_3()
                    .child(div().pt(offset).child(label))
                    .child(column),
            )
    }
}

/// A section's large heading.
fn section_title(title: &'static str, cx: &axlauncher_ui::App) -> Div {
    div()
        .text_size(px(30.))
        .line_height(px(40.))
        .font_weight(axlauncher_ui::FontWeight::EXTRA_BOLD)
        .text_color(cx.theme().foreground)
        .child(title)
}

#[cfg(test)]
#[path = "../../../../tests/frontend/app/src/panel/home.rs"]
mod tests;
