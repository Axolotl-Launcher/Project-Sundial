// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use crate::i18n::tr;
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    AnyElement, Button, Context, Disableable, IntoElement, Sizable, Window, h_flex,
};

use super::{Discover, Output, PageCursor, Query};

impl Discover {
    pub(super) fn render_pagination(
        &self,
        paged: bool,
        next: Option<PageCursor>,
        cx: &Context<'_, Self>,
    ) -> Option<AnyElement> {
        if !paged && next.is_none() {
            return None;
        }
        let loading = self.request.is_some();
        Some(
            h_flex()
                .gap_2()
                .when(paged, |row| {
                    row.child(
                        Button::new("catalog-first-page")
                            .outline()
                            .small()
                            .label(tr(cx, "discover.first-page"))
                            .disabled(loading)
                            .on_click(
                                cx.listener(|view, _, window, cx| view.page(None, window, cx)),
                            ),
                    )
                })
                .when_some(next, |row, cursor| {
                    row.child(Self::next_page_button(cursor, loading, cx))
                })
                .into_any_element(),
        )
    }

    fn next_page_button(cursor: PageCursor, loading: bool, cx: &Context<'_, Self>) -> Button {
        Button::new("catalog-next-page")
            .outline()
            .small()
            .label(tr(cx, "discover.next-page"))
            .disabled(loading)
            .on_click(
                cx.listener(move |view, _, window, cx| view.page(Some(cursor.clone()), window, cx)),
            )
    }

    pub(in crate::discover) fn page(
        &mut self,
        cursor: Option<PageCursor>,
        window: &Window,
        cx: &mut Context<'_, Self>,
    ) {
        let query = match &self.output {
            Some(Output::Search {
                term, kind, order, ..
            }) => Query::Search {
                scope: self.scope,
                target: None,
                term: term.clone(),
                kind: *kind,
                order: *order,
                cursor,
            },
            Some(Output::Project(project)) => Query::Versions {
                provider: project.project.source,
                project_id: project.project.id.clone(),
                cursor,
            },
            _ => return,
        };
        self.start(query, window, cx);
    }
}
