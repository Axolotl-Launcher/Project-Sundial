// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_core::desktop::instance_model::InstanceId;
#[cfg(feature = "dev-tools")]
use axlauncher_ui::GroupBox;
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, AnyElement, Context, DesignIcon, ElementId, Icon, IconName, IntoElement, Label,
    MouseButton, NavigationDirection, NavigationLayout, PageLayout, Render, Window, WindowExt, div,
    h_flex, page_scroll, quiet_toast, shell_title_bar, v_flex,
};

use crate::i18n::tr;

use super::{CreationOrigin, RootView};

mod backdrop;
mod breadcrumbs;
mod instance_content;
pub(crate) mod navigation;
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
    pub(super) fn navigation_id(self) -> &'static str {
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

    fn is_workflow(self) -> bool {
        matches!(self, Self::InstanceUpgrade(_) | Self::InstanceExport(_))
    }

    fn label(self, cx: &axlauncher_ui::App) -> &'static str {
        tr(cx, self.label_key())
    }

    fn label_key(self) -> &'static str {
        match self {
            Self::Home => "navigation.home",
            Self::Article => "news.title",
            Self::Instances => "navigation.instances",
            Self::NewInstance(_) => "library.new",
            Self::Screenshots => "navigation.screenshots",
            Self::InstanceContent(_) => "navigation.instance-content",
            Self::InstanceUpgrade(_) => "upgrade.title",
            Self::InstanceExport(_) => "instance-export.title",
            Self::Discover => "navigation.discover",
            Self::Downloads => "navigation.downloads",
            Self::Rooms => "navigation.rooms",
            Self::Lab => "navigation.lab",
            Self::Accounts => "navigation.accounts",
            Self::Settings => "navigation.settings",
            #[cfg(feature = "dev-tools")]
            Self::Debug => "navigation.debug",
            #[cfg(feature = "dev-tools")]
            Self::ComponentPreview => "navigation.component-preview",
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

    fn browse_resources(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.select_page(Page::Discover, window, cx);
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
            Page::ComponentPreview => vec![self.debug.component_preview.clone().into_any_element()],
            #[cfg(feature = "dev-tools")]
            Page::Debug => vec![
                self.debug.content_debug.clone().into_any_element(),
                self.render_launch(cx),
                self.render_download_debug(cx),
                super::ai_server_debug::render_group(self.debug.ai_server_debug.clone(), cx),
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
            .child(self.debug.download_debug.clone())
            .into_any_element()
    }
}

impl Render for RootView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        self.flush_toasts(window, cx);
        self.collect_artwork(window, cx);
        let layout = NavigationLayout::current(cx);
        let mut frame = layout.frame(window, cx);
        let account = self.accounts.read(cx).title_account(cx, window);
        frame.prepare_account(
            account,
            self.home_page_is_open(),
            layout.is_top(),
            window,
            cx,
        );
        let navigation = self.page_trail(layout.is_top(), cx);
        let back = navigation.as_ref().is_some_and(|path| path.back.is_some());
        let menu = layout
            .is_top()
            .then(|| self.top_navigation(&mut frame, back, window, cx));
        let header = shell_title_bar(
            crate::DISPLAY_NAME,
            navigation,
            self.title_tools(frame, cx),
            [tr(cx, "window.close"), tr(cx, "window.exit-fullscreen")],
            (frame, menu),
            window,
            cx,
        );
        let radii = axlauncher_ui::kit::component::window_corner_radii(window, cx);
        Self::external_drop_target(cx)
            .rounded_tl(radii.top_left)
            .rounded_tr(radii.top_right)
            .rounded_bl(radii.bottom_left)
            .rounded_br(radii.bottom_right)
            .bg(cx.theme().sidebar.opacity(backdrop::chrome_opacity(
                self.backdrop,
                cx.theme().is_dark(),
                window.appearance(),
            )))
            .when(back, |root| {
                root.on_mouse_down(
                    MouseButton::Navigate(NavigationDirection::Back),
                    cx.listener(|view, _, window, cx| view.go_back(window, cx)),
                )
            })
            .child(header)
            .child(
                h_flex()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .child(self.render_sidebar(frame, window, cx))
                    .child(
                        self.render_page(window, cx)
                            .rounded_br(radii.bottom_right)
                            .when(layout.is_top(), |page| page.rounded_bl(radii.bottom_left)),
                    ),
            )
            .children(axlauncher_ui::dialog_smoke(window, cx))
    }
}

impl RootView {
    fn external_drop_target(cx: &Context<'_, Self>) -> axlauncher_ui::Stateful<axlauncher_ui::Div> {
        v_flex()
            .size_full()
            .id("launcher-external-drop")
            .on_drop(cx.listener(Self::receive_drop))
            .drag_over::<axlauncher_ui::ExternalPaths>(|style, _, _, cx| {
                style.border_2().border_color(cx.theme().primary)
            })
    }

    fn render_page_content(
        &mut self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> axlauncher_ui::Div {
        let layout = PageLayout::new(window, cx);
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
