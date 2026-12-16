// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Menus whose items grow while open: items rebuilt from a source entity,
//! and a request for the next page as the list scrolls near its end.

use std::rc::Rc;

use crate::{App, Context, Entity, Subscription, Window, tokens};

use super::{MenuEntry, QuietMenu, QuietMenuItem};

/// Rows left below the viewport when a growing list asks for its next page.
const SCROLL_END_ROWS: f32 = 3.;

pub(super) type LiveBuild = Rc<dyn Fn(&App) -> Vec<QuietMenuItem>>;
pub(super) type ScrollEnd = Rc<dyn Fn(&mut Window, &mut App)>;

/// Items rebuilt from a source entity, so a list can grow while it is open.
pub(super) struct LiveItems {
    start: usize,
    build: LiveBuild,
    _observation: Subscription,
}

impl QuietMenu {
    /// Builds a bounded set of matches from the current query for large pickers.
    pub fn search_items(
        self,
        placeholder: impl Into<crate::SharedString>,
        build: impl Fn(&str, &App) -> Vec<QuietMenuItem> + 'static,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Self {
        let menu = self.searchable(placeholder, window, cx);
        let Some(input) = menu.search_input.clone() else {
            return menu;
        };
        menu.live_items(&input, move |input, cx| build(input.value().trim(), cx), cx)
    }

    /// Appends items built from `source` and rebuilds them whenever it changes,
    /// keeping the highlight and scroll position.
    pub fn live_items<T: 'static>(
        mut self,
        source: &Entity<T>,
        build: impl Fn(&T, &App) -> Vec<QuietMenuItem> + 'static,
        cx: &mut Context<'_, Self>,
    ) -> Self {
        let source_handle = source.clone();
        let build: LiveBuild = Rc::new(move |cx| build(source_handle.read(cx), cx));
        let start = self.entries.len();
        self.entries.extend(
            build(cx)
                .into_iter()
                .map(|item| MenuEntry::Item(Box::new(item))),
        );
        let observation = cx.observe(source, |menu, _, cx| menu.refresh_live(cx));
        self.live = Some(LiveItems {
            start,
            build,
            _observation: observation,
        });
        self
    }

    /// Asks for more entries once the list scrolls near its end, or when the
    /// entries so far do not fill the list. The handler should ignore a
    /// request while one is in flight or when nothing more exists.
    pub fn on_scroll_end(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_scroll_end = Some(Rc::new(handler));
        self
    }

    pub(super) fn refresh_live(&mut self, cx: &mut Context<'_, Self>) {
        let Some(live) = &self.live else {
            return;
        };
        let items = (live.build)(cx);
        self.entries.truncate(live.start);
        self.entries.extend(
            items
                .into_iter()
                .map(|item| MenuEntry::Item(Box::new(item))),
        );
        self.sync_highlight_after_search(cx);
        cx.notify();
    }

    /// Requests the next entries when the scroll position nears the end.
    pub(super) fn request_more_near_end(&self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let Some(handler) = self.on_scroll_end.clone() else {
            return;
        };
        let remaining = self.scroll_handle.max_offset().y + self.scroll_handle.offset().y;
        if remaining > tokens::MENU_ITEM_HEIGHT * SCROLL_END_ROWS {
            return;
        }
        cx.defer_in(window, move |_, window, cx| handler(window, cx));
    }
}
