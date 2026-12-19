// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! The navigation sidebar and scrollable page layout.

use axlauncher_core::desktop::instance_model::InstanceId;
#[cfg(feature = "dev-tools")]
use axlauncher_ui::GroupBox;
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, AnyElement, Button, Context, DesignIcon, Disableable, Div, ElementId, Icon,
    IconName, IntoElement, Label, PageLayout, Render, ScrollableElement, Sizable, Window, h_flex,
    navigation_rail, navigation_tile, shell_title_bar, v_flex,
};

use crate::i18n::tr;

use super::RootView;

mod breadcrumbs;
mod instance_content;
mod navigation;
mod settings;
pub(super) use navigation::Navigation;

/// Corner where the page surface meets the title bar and navigation rail.
const PAGE_RADIUS: axlauncher_ui::Pixels = axlauncher_ui::px(10.);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Page {
    Home,
    Instances,
    InstanceContent(InstanceId),
    InstanceUpgrade(InstanceId),
    InstanceExport(InstanceId),
    Discover,
    Downloads,
    Lab,
    Accounts,
    Settings,
    #[cfg(feature = "dev-tools")]
    Debug,
    #[cfg(feature = "dev-tools")]
    ComponentPreview,
}

impl Page {
    fn label(self, cx: &axlauncher_ui::App) -> &'static str {
        match self {
            Self::Home => tr(cx, "navigation.home"),
            Self::Instances => tr(cx, "navigation.instances"),
            Self::InstanceContent(_) => tr(cx, "navigation.instance-content"),
            Self::InstanceUpgrade(_) => tr(cx, "upgrade.title"),
            Self::InstanceExport(_) => tr(cx, "instance-export.title"),
            Self::Discover => tr(cx, "navigation.discover"),
            Self::Downloads => tr(cx, "navigation.downloads"),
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
            Self::Instances
            | Self::InstanceContent(_)
            | Self::InstanceUpgrade(_)
            | Self::InstanceExport(_) => "navigate-instances",
            Self::Discover => "navigate-discover",
            Self::Downloads => "navigate-downloads",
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
            Self::Home => DesignIcon::House.into(),
            Self::Instances
            | Self::InstanceContent(_)
            | Self::InstanceUpgrade(_)
            | Self::InstanceExport(_) => DesignIcon::LibraryBig.into(),
            Self::Discover => DesignIcon::Compass.into(),
            Self::Downloads => DesignIcon::Download.into(),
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
fn primary_tiles(tile: impl Fn(Page) -> AnyElement) -> [AnyElement; 4] {
    [
        tile(Page::Home),
        tile(Page::Discover),
        tile(Page::Instances),
        tile(Page::Lab),
    ]
}

impl RootView {
    fn render_sidebar(&self, cx: &Context<'_, Self>) -> AnyElement {
        let primary = primary_tiles(|page| self.navigation_button(page, cx).into_any_element());
        let footer = [
            Page::Accounts,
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
        let head = (page == Page::Accounts)
            .then(|| self.accounts.read(cx).head())
            .flatten();
        let tile = if let Some(head) = head {
            let art = axlauncher_ui::img(head)
                .size(axlauncher_ui::px(22.))
                .rounded_sm();
            axlauncher_ui::navigation_tile_with_art(id, art, page.label(cx), selected, cx)
        } else {
            navigation_tile(id, page.icon(), page.label(cx), selected, cx)
        };
        tile.on_click(cx.listener(move |view, _, window, cx| {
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
        if self.page == Page::Instances {
            self.check_instance_directories(cx);
        }
    }

    fn render_header(&self, layout: PageLayout, cx: &Context<'_, Self>) -> Div {
        let tools = h_flex().justify_end();

        #[cfg(feature = "dev-tools")]
        if self.page == Page::ComponentPreview {
            return layout.header(self.page.label(cx), tools, cx);
        }
        let reload = Button::new("reload-all")
            .label(tr(cx, "navigation.reload"))
            .disabled(self.settings_client.is_none())
            .on_click(cx.listener(|view, _, window, cx| view.reload(window, cx)));
        layout.header(self.page.label(cx), tools.child(reload), cx)
    }

    pub(super) fn download_page_request(
        &mut self,
        _: &axlauncher_ui::Entity<super::downloads::DownloadsPanel>,
        request: &super::downloads::PageRequest,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let page = match request {
            super::downloads::PageRequest::Tasks => Page::Downloads,
            super::downloads::PageRequest::Limits => {
                self.navigation.settings = navigation::SettingsSection::Network;
                Page::Settings
            }
        };
        self.select_page(page, window, cx);
    }

    fn title_tools(&self) -> Vec<AnyElement> {
        vec![self.download_indicator.clone().into_any_element()]
    }

    /// The settings notice and the latest operation result, when either exists.
    fn render_notices(&self, cx: &Context<'_, Self>) -> Option<axlauncher_ui::Div> {
        let notice = self.notice.clone().or_else(|| {
            self.settings
                .as_ref()
                .and_then(|settings| crate::settings_notice(settings.origin(), cx))
        });
        if notice.is_none() && self.operation_feedback.is_none() {
            return None;
        }
        Some(
            v_flex()
                .gap_2()
                .children(notice.map(|notice| {
                    Label::new(notice)
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                }))
                .when_some(self.operation_feedback.as_ref(), |notices, feedback| {
                    notices.child(self.render_operation_feedback(feedback, cx))
                }),
        )
    }

    /// Pages that draw their own toolbar band edge to edge and manage their scrolling.
    fn page_is_full_bleed(&self) -> bool {
        matches!(
            self.page,
            Page::Lab
                | Page::Downloads
                | Page::Accounts
                | Page::Discover
                | Page::Instances
                | Page::InstanceContent(_)
                | Page::InstanceUpgrade(_)
                | Page::InstanceExport(_)
        )
    }

    fn render_operation_feedback(
        &self,
        feedback: &Result<String, String>,
        cx: &Context<'_, Self>,
    ) -> impl IntoElement + use<> {
        let (message, color) = match feedback {
            Ok(message) => (message, cx.theme().success),
            Err(message) => (message, cx.theme().danger),
        };
        h_flex()
            .gap_2()
            .child(
                Label::new(message.clone())
                    .min_w_0()
                    .text_sm()
                    .text_color(color),
            )
            .child(
                Button::new("dismiss-operation-feedback")
                    .small()
                    .label(tr(cx, "navigation.dismiss-feedback"))
                    .on_click(cx.listener(|view, _, _, cx| {
                        view.operation_feedback = None;
                        cx.notify();
                    })),
            )
    }

    fn page_sections(
        &mut self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Vec<AnyElement> {
        match self.page {
            Page::Home => vec![self.render_home(cx)],
            Page::Instances => vec![self.render_instances(window, cx)],
            Page::InstanceUpgrade(_) | Page::InstanceExport(_) => {
                vec![self.navigation.workflow_body()]
            }
            Page::InstanceContent(_) => vec![self.render_instance_content(window, cx)],
            Page::Discover => vec![self.discover.clone().into_any_element()],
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
        // A client-decorated Linux window rounds its corners; every fill that
        // touches one follows the radius.
        let radii = axlauncher_ui::kit::component::window_corner_radii(window, cx);
        v_flex()
            .size_full()
            .rounded_tl(radii.top_left)
            .rounded_tr(radii.top_right)
            .rounded_bl(radii.bottom_left)
            .rounded_br(radii.bottom_right)
            .bg(cx.theme().title_bar)
            .child(shell_title_bar(
                axlauncher_core::BRAND_NAME,
                self.page_trail(cx),
                self.title_tools(),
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
        let page = page.child(self.render_header(layout, cx));
        if self.page == Page::Settings {
            return page.children(self.page_sections(window, cx));
        }
        page.child(
            v_flex()
                .flex_1()
                .min_h_0()
                .overflow_y_scrollbar()
                .id(ElementId::Name(
                    format!("page-scroll-{}", self.page.navigation_id()).into(),
                ))
                .child(
                    layout
                        .body()
                        .gap_5()
                        .children(self.page_sections(window, cx)),
                ),
        )
    }
}

#[cfg(test)]
#[path = "../../../../tests/frontend/app/src/panel/shell.rs"]
mod tests;
