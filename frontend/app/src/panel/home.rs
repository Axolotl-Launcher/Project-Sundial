// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Home scrolls through three sections: the instance, its information and the news.

use axlauncher_core::desktop::settings::{HomePreferences, SettingsRequest};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, AnyElement, Button, ButtonVariants, Context, DesignIcon, Div, Icon, IntoElement,
    Pixels, Placement, ScrollEvent, SurfaceLevels, Window, div, h_flex, px, v_flex,
};

use crate::i18n::tr;

use super::RootView;

mod scroll_list;
use scroll_list::{scroll_list, scrollbar};
mod hero;
mod info;
mod inventory;
mod launch;
mod news;
mod picker;
mod quick;
mod recent;
mod scroll;
mod servers;
mod stats;
mod sticky;
mod titles;
mod widgets;

pub(super) type OpenArticle = std::rc::Rc<dyn Fn(&str, &mut Window, &mut axlauncher_ui::App)>;

/// The page's content inset on either side.
const INSET: Pixels = px(72.);
const INSET_COMPACT: Pixels = px(28.);
const COMPACT_WIDTH: Pixels = px(1000.);
const SWITCHER_END: Pixels = px(14.);
const NAME_TEXT_MIN: Pixels = px(30.);
const NAME_TEXT_MAX: Pixels = px(56.);
const TITLE_GUTTER: Pixels = px(16.);
const TITLE_WIDTH_EM: f32 = 12.;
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

    fn button(self, active: bool, cx: &axlauncher_ui::App) -> Button {
        let (fill, text) = if active {
            (
                cx.theme().sidebar_accent,
                cx.theme().sidebar_accent_foreground,
            )
        } else {
            (
                axlauncher_ui::transparent_black(),
                cx.theme().sidebar_foreground,
            )
        };
        let label = tr(cx, self.label());
        Button::new(self.label())
            .ghost()
            .px_0()
            .py_0()
            .tooltip(label)
            .tooltip_placement(Placement::Left)
            .accessibility_label(label)
            .toggled(active)
            .debug_selector(move || self.label().into())
            .size(SWITCHER_CELL)
            .rounded_full()
            .bg(fill)
            .text_color(text)
            .child(Icon::new(self.icon()).size(px(19.)).text_color(text))
    }

    fn icon(self) -> DesignIcon {
        match self {
            Self::Instance => DesignIcon::Boxes,
            Self::Info => DesignIcon::LayoutGrid,
            Self::News => DesignIcon::Newspaper,
        }
    }
}

#[derive(Default)]
struct WidgetLayout {
    saving: bool,
    editing: bool,
    calendar_day: Option<jiff::civil::Date>,
    table: bool,
    pinned_list: bool,
    pinned_scroll: axlauncher_ui::ScrollHandle,
}

/// Quick Play data, page content and scroll position.
pub(super) struct HomeState {
    news: news::Feed,
    reader: Option<axlauncher_ui::Entity<news::Reader>>,
    failed_installs: std::collections::HashSet<std::path::PathBuf>,
    quick: quick::Quick,
    inventories: inventory::Inventories,
    widgets: WidgetLayout,
    stats: stats::Stats,
    scroll: scroll::Scroll,
    titles: titles::Titles,
}

impl HomeState {
    pub(super) fn reset_scroll(&mut self) {
        self.scroll.reset();
        self.titles = titles::Titles::default();
    }

    pub(super) fn new(cx: &mut axlauncher_ui::App) -> Self {
        Self {
            news: news::Feed::new(cx),
            reader: None,
            failed_installs: std::collections::HashSet::new(),
            quick: quick::Quick::default(),
            inventories: inventory::Inventories::default(),
            widgets: WidgetLayout::default(),
            stats: stats::Stats::default(),
            scroll: scroll::Scroll::default(),
            titles: titles::Titles::default(),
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
    fn heading_top(self) -> Pixels {
        px(if self.inset < INSET { 40. } else { 84. })
    }

    fn section(self, window: &Window) -> (Div, Pixels) {
        let layout = axlauncher_ui::PageLayout::new(window);
        let inset = self.inset.max(SWITCHER_END + SWITCHER_CELL + px(16.));
        let width = layout.content_width() + layout.inset() * 2. - inset * 2.;
        let section = v_flex()
            .w_full()
            .flex_shrink_0()
            .pt(sticky::HEIGHT + px(36.))
            .px(inset)
            .pb_8();
        (section, width)
    }

    fn new(window: &Window) -> Self {
        let size = window.viewport_size();
        let inset = if size.width < COMPACT_WIDTH {
            INSET_COMPACT
        } else {
            INSET
        };
        Self {
            page: (size.height - axlauncher_ui::TITLE_BAR_HEIGHT).max(px(480.)),
            inset,
            name: (size.width * 0.037).clamp(NAME_TEXT_MIN, NAME_TEXT_MAX),
        }
    }
}

impl RootView {
    pub(super) fn fade_home_exit(mut page: Div, cx: &axlauncher_ui::App) -> Div {
        // GPUI applies inherited opacity to each layer, which weakens the cover wash.
        let opacity = page.style().opacity.take().unwrap_or(1.);
        let shade = cx.theme().background.opacity(1. - opacity);
        page.child(
            div()
                .absolute()
                .inset_0()
                .rounded_tl(axlauncher_ui::PAGE_RADIUS)
                .bg(shade),
        )
    }

    fn home_preferences(&self) -> HomePreferences {
        self.settings.as_ref().map(|s| s.home()).unwrap_or_default()
    }

    fn save_home(&mut self, value: HomePreferences, window: &Window, cx: &mut Context<'_, Self>) {
        let Some(service) = self.settings_client.as_ref() else {
            return;
        };
        if self.home.widgets.saving || self.settings_readonly() {
            return;
        }
        self.home.widgets.saving = true;
        self.submit_settings(
            "home-preferences",
            service.submit(SettingsRequest::Home(value)),
            Self::saved_home,
            window,
            cx,
        );
        cx.notify();
    }

    fn saved_home(
        &mut self,
        result: Result<(), axlauncher_core::desktop::settings::SettingsCommandError>,
        _: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.home.widgets.saving = false;
        if let Err(error) = result {
            self.show_operation_error(error.to_string());
        }
        cx.notify();
    }

    /// Lays the three sections out in one scroll area under the pinned bar and switcher.
    pub(super) fn render_home(
        &mut self,
        open: OpenArticle,
        browse: hero::BrowseResources<Self>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let scroll::Frame {
            geometry,
            progress,
            current,
            news_visible,
            sections,
        } = self.home.scroll.frame(window, cx);
        let sections = sections
            .child(self.home_hero(geometry, progress, browse, window, cx))
            .child(self.home_info(geometry, window, cx))
            .child(self.home_news(open, geometry, news_visible, window, cx));
        div()
            .relative()
            .size_full()
            .overflow_hidden()
            .on_scroll(cx.listener(move |view, event, window, cx| {
                view.home_wheel(event, geometry, window, cx);
            }))
            .child(sections)
            .children(self.home_sticky(geometry, progress, cx))
            .child(self.home_switcher(geometry, current, cx))
            .into_any_element()
    }

    /// Section shortcuts stay fixed while the page scrolls.
    fn home_switcher(&self, geometry: Geometry, current: Section, cx: &Context<'_, Self>) -> Div {
        let surfaces = SurfaceLevels::current(cx);
        let mut column = v_flex()
            .p_1()
            .gap_1()
            .rounded_full()
            .bg(surfaces.card)
            .border_1()
            .border_color(surfaces.border)
            .shadow(axlauncher_ui::artwork_shadow(cx));
        for section in Section::ALL {
            let button = section.button(section == current, cx);
            let input = scroll::Input::Section(section);
            let select = cx.listener(move |view, _, _, cx| view.home_scroll(input, geometry, cx));
            column = column.child(button.on_click(select));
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

impl RootView {
    fn home_wheel(
        &mut self,
        event: &ScrollEvent,
        geometry: Geometry,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let delta = -event.delta.pixel_delta(window.line_height()).y;
        if delta == px(0.) {
            return;
        }
        cx.stop_propagation();
        self.home_scroll(scroll::Input::Wheel(delta), geometry, cx);
    }

    fn home_scroll(
        &mut self,
        input: scroll::Input,
        geometry: Geometry,
        cx: &mut Context<'_, Self>,
    ) {
        self.close_titles(cx);
        let update = self
            .home
            .scroll
            .navigate(input, geometry, self.home.news.initial(), cx);
        if update.load_news {
            self.load_news(cx);
        }
        self.accounts.update(cx, |panel, cx| panel.dismiss_menu(cx));
        if update.changed {
            cx.notify();
        }
    }
}

fn hero_button(button: Button) -> Button {
    dock_button(button)
        .h(px(48.))
        .px(px(23.))
        .icon_size(px(20.))
        .text_size(px(17.))
}

pub(super) fn dock_button(button: Button) -> Button {
    button
        .h(px(44.))
        .rounded(px(12.))
        .px(px(20.))
        .text_size(px(15.))
        .icon_size(px(17.))
        .content_gap(px(8.))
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

#[cfg(all(test, debug_assertions))]
pub(in crate::panel) use tests::home_window;
