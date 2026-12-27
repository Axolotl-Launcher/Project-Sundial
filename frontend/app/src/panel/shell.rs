// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! The navigation sidebar and scrollable page layout.

use axlauncher_core::desktop::instance_model::InstanceId;
#[cfg(feature = "dev-tools")]
use axlauncher_ui::GroupBox;
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, AnyElement, Button, Context, DesignIcon, ElementId, Icon, IconName, IntoElement,
    Label, MouseButton, NavigationDirection, PageLayout, Render, Window, WindowExt, div, h_flex,
    navigation_rail, navigation_tile, page_scroll, quiet_toast, shell_title_bar, v_flex,
};

use crate::i18n::tr;

use super::{CreationOrigin, RootView};

mod breadcrumbs;
mod instance_content;
mod navigation;
pub(super) mod rooms;
mod settings;
mod sidebar;
mod title_tools;
pub(super) use navigation::Navigation;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Page {
    Home,
    Article,
    Instances,
    NewInstance(CreationOrigin),
    Screenshots,
    InstanceContent(InstanceId),
    InstanceUpgrade(InstanceId),
    InstanceExport(InstanceId),
    Discover,
    Downloads,
    Lab,
    Rooms,
    Accounts,
    Settings,
    #[cfg(feature = "dev-tools")]
    Debug,
    #[cfg(feature = "dev-tools")]
    ComponentPreview,
}

impl From<CreationOrigin> for Page {
    fn from(origin: CreationOrigin) -> Self {
        match origin {
            CreationOrigin::Home => Self::Home,
            CreationOrigin::Library => Self::Instances,
        }
    }
}

impl Page {
    fn is_workflow(self) -> bool {
        matches!(self, Self::InstanceUpgrade(_) | Self::InstanceExport(_))
    }

    fn label(self, cx: &axlauncher_ui::App) -> &'static str {
        match self {
            Self::Home => tr(cx, "navigation.home"),
            Self::Article => tr(cx, "news.title"),
            Self::Instances => tr(cx, "navigation.instances"),
            Self::NewInstance(_) => tr(cx, "library.new"),
            Self::Screenshots => tr(cx, "navigation.screenshots"),
            Self::InstanceContent(_) => tr(cx, "navigation.instance-content"),
            Self::InstanceUpgrade(_) => tr(cx, "upgrade.title"),
            Self::InstanceExport(_) => tr(cx, "instance-export.title"),
            Self::Discover => tr(cx, "navigation.discover"),
            Self::Downloads => tr(cx, "navigation.downloads"),
            Self::Rooms => tr(cx, "navigation.rooms"),
            Self::Lab => tr(cx, "navigation.lab"),
            Self::Accounts => tr(cx, "navigation.accounts"),
            Self::Settings => tr(cx, "navigation.settings"),
            #[cfg(feature = "dev-tools")]
            Self::Debug => tr(cx, "navigation.debug"),
            #[cfg(feature = "dev-tools")]
            Self::ComponentPreview => tr(cx, "navigation.component-preview"),
        }
    }

    fn navigation_id(self) -> &'static str {
        match self {
            Self::Home => "navigate-home",
            Self::Article => "news-reader-page",
            Self::NewInstance(_) => "new-instance-page",
            Self::Instances
            | Self::InstanceContent(_)
            | Self::InstanceUpgrade(_)
            | Self::InstanceExport(_) => "navigate-instances",
            Self::Screenshots => "navigate-screenshots",
            Self::Discover => "navigate-discover",
            Self::Downloads => "navigate-downloads",
            Self::Rooms => "navigate-rooms",
            Self::Lab => "navigate-lab",
            Self::Accounts => "navigate-accounts",
            Self::Settings => "navigate-settings",
            #[cfg(feature = "dev-tools")]
            Self::Debug => "navigate-debug",
            #[cfg(feature = "dev-tools")]
            Self::ComponentPreview => "navigate-component-preview",
        }
    }

    fn icon(self) -> Icon {
        match self {
            Self::Home | Self::Article => DesignIcon::House.into(),
            Self::NewInstance(_) => DesignIcon::Plus.into(),
            Self::Instances
            | Self::InstanceContent(_)
            | Self::InstanceUpgrade(_)
            | Self::InstanceExport(_) => DesignIcon::LibraryBig.into(),
            Self::Screenshots => DesignIcon::Image.into(),
            Self::Discover => DesignIcon::Compass.into(),
            Self::Downloads => DesignIcon::Download.into(),
            Self::Rooms => DesignIcon::Network.into(),
            Self::Lab => IconName::Globe.into(),
            Self::Accounts => IconName::User.into(),
            Self::Settings => IconName::Settings.into(),
            #[cfg(feature = "dev-tools")]
            Self::Debug => IconName::SquareTerminal.into(),
            #[cfg(feature = "dev-tools")]
            Self::ComponentPreview => IconName::Palette.into(),
        }
    }
}

// Erase each button before collecting it: a full array of styled buttons
// exhausts the Windows main-thread stack during an unoptimized first paint.
fn primary_tiles(tile: impl Fn(Page) -> AnyElement) -> [AnyElement; 6] {
    [
        tile(Page::Home),
        tile(Page::Discover),
        tile(Page::Instances),
        tile(Page::Screenshots),
        tile(Page::Rooms),
        tile(Page::Lab),
    ]
}

impl RootView {
    fn sync_panel_visibility(&mut self, page: Page, cx: &mut Context<'_, Self>) {
        if (self.page == Page::Screenshots) != (page == Page::Screenshots) {
            self.set_screenshots_visible(page == Page::Screenshots, cx);
        }
        if (self.page == Page::Rooms) != (page == Page::Rooms) {
            self.rooms
                .update(cx, |rooms, cx| rooms.set_visible(page == Page::Rooms, cx));
        }
        if (self.page == Page::Downloads) != (page == Page::Downloads) {
            self.downloads
                .update(cx, |view, cx| view.set_visible(page == Page::Downloads, cx));
        }
    }

    pub(super) fn manage_room_connections(
        &mut self,
        _: &axlauncher_ui::Entity<rooms::RoomsPanel>,
        _: &rooms::ManageConnections,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.navigation.return_to_rooms = true;
        self.reveal_setting(navigation::SettingsSection::Connections, window, cx);
        self.select_page(Page::Settings, window, cx);
    }

    fn render_sidebar(&self, cx: &Context<'_, Self>) -> AnyElement {
        let primary = primary_tiles(|page| self.navigation_button(page, cx).into_any_element());
        let footer = [
            Page::Settings,
            #[cfg(feature = "dev-tools")]
            Page::Debug,
            #[cfg(feature = "dev-tools")]
            Page::ComponentPreview,
        ]
        .map(|page| self.navigation_button(page, cx).into_any_element());
        navigation_rail("main-sidebar", primary, footer)
    }

    fn navigation_button(&self, page: Page, cx: &Context<'_, Self>) -> Button {
        let id = ElementId::Name(page.navigation_id().into());
        let selected = self.selected_page() == page;
        let tile = navigation_tile(id, page.sidebar_icon(), page.label(cx), selected, cx);
        tile.debug_selector(move || page.navigation_id().into())
            .on_click(cx.listener(move |view, _, window, cx| {
                view.select_page(page, window, cx);
            }))
    }

    pub(super) fn observe_instance_window(&self, window: &mut Window, cx: &mut Context<'_, Self>) {
        cx.observe_window_activation(window, Self::instance_window_activation)
            .detach();
    }

    fn instance_window_activation(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if !window.is_window_active() {
            return;
        }
        if self.page == Page::Discover {
            self.discover
                .update(cx, |view, cx| view.window_activated(cx));
        }
        if self.page == Page::Screenshots && !self.screenshots.read(cx).busy() {
            self.refresh_screenshots(cx);
        }
        if self.page == Page::Instances {
            self.check_instance_directories(cx);
        } else if self.home_page_is_open() {
            self.refresh_home(true, cx);
        }
    }

    fn render_notices(&self, cx: &Context<'_, Self>) -> Option<axlauncher_ui::Div> {
        let notice = self.notice.clone().or_else(|| {
            self.settings
                .as_ref()
                .and_then(|settings| crate::settings_notice(settings.origin(), cx))
        })?;
        Some(
            div().child(
                Label::new(notice)
                    .text_xs()
                    .text_color(cx.theme().muted_foreground),
            ),
        )
    }

    fn flush_toasts(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        for (kind, message) in self.pending_toasts.drain(..) {
            let toast = quiet_toast(kind, message, cx);
            window.defer(cx, move |window, cx| window.push_notification(toast, cx));
        }
    }

    /// Pages that draw their own toolbar band edge to edge and manage their scrolling.
    fn page_is_full_bleed(&self) -> bool {
        matches!(
            self.page,
            Page::Lab
                | Page::Rooms
                | Page::Home
                | Page::Article
                | Page::Downloads
                | Page::Accounts
                | Page::Settings
                | Page::Discover
                | Page::Screenshots
                | Page::Instances
                | Page::InstanceContent(_)
                | Page::InstanceUpgrade(_)
                | Page::InstanceExport(_)
        )
    }

    fn article_link(cx: &Context<'_, Self>) -> super::home::OpenArticle {
        let owner = cx.weak_entity();
        std::rc::Rc::new(move |url, window, cx| {
            owner
                .update(cx, |root, cx| root.open_article(url, window, cx))
                .unwrap_or_else(|error| tracing::debug!(%error, "Home closed"));
        })
    }

    fn page_sections(
        &mut self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Vec<AnyElement> {
        match self.page {
            Page::Home => {
                vec![self.render_home(Self::article_link(cx), Self::browse_resources, window, cx)]
            }
            Page::Article => self.article_body().into_iter().collect(),
            Page::Instances => vec![self.render_instances(window, cx)],
            Page::NewInstance(_) => vec![self.profile_creation.clone().into_any_element()],
            Page::Screenshots => vec![self.screenshots.clone().into_any_element()],
            Page::InstanceUpgrade(_) | Page::InstanceExport(_) => {
                vec![self.navigation.workflow_body()]
            }
            Page::InstanceContent(_) => vec![self.render_instance_content(window, cx)],
            Page::Discover => vec![self.discover.clone().into_any_element()],
            Page::Rooms => vec![self.rooms.clone().into_any_element()],
            Page::Lab => vec![self.lab.clone().into_any_element()],
            Page::Downloads => vec![self.downloads.clone().into_any_element()],
            Page::Accounts => vec![self.accounts.clone().into_any_element()],
            Page::Settings => vec![self.settings_page(window, cx).into_any_element()],
            #[cfg(feature = "dev-tools")]
            Page::ComponentPreview => vec![self.component_preview.clone().into_any_element()],
            #[cfg(feature = "dev-tools")]
            Page::Debug => vec![
                self.content_debug.clone().into_any_element(),
                self.render_launch(cx),
                self.render_download_debug(cx),
                self.render_activity(cx),
            ],
        }
    }
    #[cfg(feature = "dev-tools")]
    fn render_download_debug(&self, cx: &Context<'_, Self>) -> AnyElement {
        let muted = cx.theme().muted_foreground;
        GroupBox::new()
            .id("download-debug")
            .title(
                Label::new(tr(cx, "navigation.download-debug"))
                    .text_sm()
                    .text_color(muted),
            )
            .child(self.download_debug.clone())
            .into_any_element()
    }
}

impl Render for RootView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        self.flush_toasts(window, cx);
        self.collect_artwork(window, cx);
        let navigation = self.page_trail(cx);
        // A client-decorated Linux window rounds its corners; every fill that
        // touches one follows the radius.
        let radii = axlauncher_ui::kit::component::window_corner_radii(window, cx);
        v_flex()
            .size_full()
            .rounded_tl(radii.top_left)
            .rounded_tr(radii.top_right)
            .rounded_bl(radii.bottom_left)
            .rounded_br(radii.bottom_right)
            // The title bar paints its own chrome fill. The root fill is the
            // sidebar rail's surface, visible beside and below the page.
            .bg(cx.theme().sidebar)
            .when(navigation.back.is_some(), |root| {
                root.on_mouse_down(
                    MouseButton::Navigate(NavigationDirection::Back),
                    cx.listener(|view, _, window, cx| view.go_back(window, cx)),
                )
            })
            .child(shell_title_bar(
                crate::DISPLAY_NAME,
                navigation,
                self.title_tools(cx),
                tr(cx, "window.close"),
                tr(cx, "window.exit-fullscreen"),
                window,
                cx,
            ))
            .child(
                h_flex()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .child(self.render_sidebar(cx))
                    .child(self.render_page(window, cx).rounded_br(radii.bottom_right)),
            )
            .children(axlauncher_ui::dialog_smoke(window, cx))
    }
}

impl RootView {
    fn render_page_content(
        &mut self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> axlauncher_ui::Div {
        let layout = PageLayout::new(window);
        let page = v_flex().size_full().min_h_0().min_w_0().children(
            self.render_notices(cx)
                .map(|notices| notices.px(layout.inset()).py_2()),
        );
        if self.page_is_full_bleed() {
            return page.child(
                v_flex()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .children(self.page_sections(window, cx)),
            );
        }
        if matches!(self.page, Page::NewInstance(_)) {
            let tools = h_flex().justify_end().child(self.import_modpack_button(cx));
            return page
                .child(layout.header(self.page.label(cx), tools, cx))
                .children(self.page_sections(window, cx));
        }
        let page = page.child(layout.header(self.page.label(cx), div(), cx));
        page.child(page_scroll(
            ElementId::Name(format!("page-scroll-{}", self.page.navigation_id()).into()),
            layout
                .body()
                .gap_5()
                .children(self.page_sections(window, cx)),
        ))
    }
}

#[cfg(test)]
#[path = "../../../../tests/frontend/app/src/panel/shell.rs"]
mod tests;
