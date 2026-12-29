// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Both menu placements use the same ordered destinations and routes.

use super::{Page, RootView};
use crate::i18n::{language, text, tr};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    AnyElement, App, Button, Context, Icon, IntoElement, NavigationFrame, NavigationLayout, Pixels,
    TopNavigation, Window, div, navigation_rail,
};

pub(super) const PRIMARY: [Page; 6] = [
    Page::Home,
    Page::Discover,
    Page::Instances,
    Page::Screenshots,
    Page::Rooms,
    Page::Lab,
];

pub(super) const FOOTER: &[Page] = &[
    Page::Settings,
    #[cfg(feature = "dev-tools")]
    Page::Debug,
    #[cfg(feature = "dev-tools")]
    Page::ComponentPreview,
];

impl RootView {
    pub(super) fn render_sidebar(
        &self,
        frame: NavigationFrame,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        if frame.sidebar_width() == Pixels::ZERO {
            return div().w_0().into_any_element();
        }
        let selected = self.selected_page();
        let closing = NavigationLayout::current(cx).is_top();
        let mut tile =
            |page: Page| Self::rail_tile(page, frame, selected == page, closing, window, cx);
        navigation_rail(
            "main-sidebar",
            frame,
            PRIMARY.map(&mut tile),
            FOOTER.iter().copied().map(tile),
        )
    }

    pub(super) fn top_navigation(
        &self,
        frame: &mut NavigationFrame,
        detail: bool,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let pages = PRIMARY.into_iter().chain(FOOTER.iter().copied());
        let locale = language(cx);
        let menu = TopNavigation::new(
            pages
                .clone()
                .map(|page| (page.navigation_id(), text(locale, page.top_caption_key()))),
            self.selected_page().navigation_id(),
            frame,
            self.navigation_preferences.show_labels,
            detail,
            window,
            cx,
        );
        let buttons = pages.enumerate().map(|(index, page)| {
            let button = menu.button(index, page.sidebar_icon(), page.label(cx), cx);
            Self::destination(page, button, cx)
        });
        menu.row(buttons, PRIMARY.len(), cx).into_any_element()
    }

    fn destination(page: Page, button: Button, cx: &Context<'_, Self>) -> Button {
        button
            .debug_selector(move || page.navigation_id().into())
            .on_click(cx.listener(move |view, _, window, cx| view.select_page(page, window, cx)))
    }

    // Erase each tile before collecting it to keep the Windows debug stack bounded.
    fn rail_tile(
        page: Page,
        frame: NavigationFrame,
        selected: bool,
        closing: bool,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let caption = page.rail_caption(cx);
        if closing {
            return frame
                .departing_tile(page.sidebar_icon(), caption, selected, cx)
                .into_any_element();
        }
        let button = frame.sidebar_tile(
            page.navigation_id(),
            page.sidebar_icon(),
            [page.label(cx), caption],
            selected,
            window,
            cx,
        );
        Self::destination(page, button, cx).into_any_element()
    }
}

impl Page {
    fn rail_caption(self, cx: &App) -> &'static str {
        match self {
            Self::Screenshots => tr(cx, "navigation.rail.screenshots"),
            Self::Rooms => tr(cx, "navigation.rail.rooms"),
            _ => tr(cx, self.top_caption_key()),
        }
    }

    fn top_caption_key(self) -> &'static str {
        #[cfg(feature = "dev-tools")]
        if self == Self::ComponentPreview {
            return "navigation.preview";
        }
        self.label_key()
    }

    pub(super) fn sidebar_icon(self) -> Icon {
        let data: &'static [u8] = match self {
            Self::Home => include_bytes!("../../../assets/navigation/home.svg"),
            Self::Discover => include_bytes!("../../../assets/navigation/discover.svg"),
            Self::Instances => include_bytes!("../../../assets/navigation/instances.svg"),
            Self::Screenshots => include_bytes!("../../../assets/navigation/screenshots.svg"),
            Self::Rooms => include_bytes!("../../../assets/navigation/rooms.svg"),
            Self::Lab => include_bytes!("../../../assets/navigation/lab.svg"),
            Self::Settings => include_bytes!("../../../assets/navigation/settings.svg"),
            #[cfg(feature = "dev-tools")]
            Self::Debug => include_bytes!("../../../assets/navigation/terminal.svg"),
            #[cfg(feature = "dev-tools")]
            Self::ComponentPreview => include_bytes!("../../../assets/navigation/palette.svg"),
            _ => return self.icon(),
        };
        Icon::default().data(data)
    }
}
