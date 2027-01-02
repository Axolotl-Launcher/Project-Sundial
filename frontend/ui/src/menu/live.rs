// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::rc::Rc;

use crate::{App, Context, Entity, Subscription, Window, tokens};

use super::{MenuEntry, QuietMenu, QuietMenuItem};

const SCROLL_END_ROWS: f32 = 3.;

pub(super) type LiveBuild = Rc<dyn Fn(&App) -> Vec<QuietMenuItem>>;
pub(super) type ScrollEnd = Rc<dyn Fn(&mut Window, &mut App)>;

pub(super) struct LiveItems {
    start: usize,
    build: LiveBuild,
    _observation: Subscription,
}

impl QuietMenu {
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
