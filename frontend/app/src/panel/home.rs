// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Home scrolls through three sections: the instance, its information and the news.

use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, AnyElement, Button, ButtonVariants, Context, DesignIcon, Div, Icon, IntoElement,
    Pixels, Placement, ScrollHandle, SurfaceLevels, Window, div, h_flex, px, v_flex,
};

use crate::i18n::tr;

use super::RootView;

mod hero;
mod info;
mod launch;
mod news;
mod picker;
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
    glide: Option<scroll::Glide>,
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
        self.advance_home_scroll(window, cx);
        let progress = self.home_progress(geometry);
        let sections = v_flex()
            .id("home-scroll")
            .size_full()
            // GPUI must not apply the wheel delta before the section controller.
            .overflow_hidden()
            .track_scroll(&self.home.scroll)
            .child(self.home_hero(geometry, progress, window, cx))
            .child(self.home_info(geometry, window, cx))
            .child(self.home_news(geometry, window, cx));
        div()
            .relative()
            .size_full()
            .overflow_hidden()
            .on_scroll(cx.listener(move |view, event, window, cx| {
                view.home_wheel(event, geometry, window, cx);
            }))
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
    ) -> Button {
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
        let label = tr(cx, section.label());
        Button::new(section.label())
            .ghost()
            .px_0()
            .py_0()
            .tooltip(label)
            .tooltip_placement(Placement::Left)
            .accessibility_label(label)
            .toggled(active)
            .debug_selector(move || section.label().into())
            .size(SWITCHER_CELL)
            .rounded_full()
            .bg(fill)
            .text_color(text)
            .child(Icon::new(section.icon()).size(px(19.)).text_color(text))
            .on_click(cx.listener(move |view, _, _, cx| view.home_glide_to(section, geometry, cx)))
    }

    /// Section shortcuts stay fixed while the page scrolls.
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
        h_flex()
            .absolute()
            .right(SWITCHER_END)
            .top_0()
            .bottom_0()
            .items_center()
            .child(column)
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
