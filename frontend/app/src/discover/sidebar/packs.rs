// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Modrinth indexes dependencies across releases, including past releases.

use super::{Browse, hint, related_placeholder, request, section, tr};
use axlauncher_core::desktop::content_catalog::{PackPage, ProjectSummary, containing_packs};
use axlauncher_ui::{
    Context, IntoElement, Render, ScrollableElement, Task, Window, compact_secondary_button,
    prelude::*, px, v_flex,
};

pub(in crate::discover) struct Packs {
    project: String,
    browse: Browse,
    items: Vec<ProjectSummary>,
    next: Option<u32>,
    pending: Option<Task<()>>,
    failed: bool,
}

impl Packs {
    pub(super) fn new(project: String, browse: Browse, cx: &mut Context<'_, Self>) -> Self {
        let mut list = Self {
            project,
            browse,
            items: Vec::new(),
            next: Some(0),
            pending: None,
            failed: false,
        };
        list.load(cx);
        list
    }

    fn load(&mut self, cx: &mut Context<'_, Self>) {
        let Some(offset) = self.next else { return };
        if self.pending.is_some() {
            return;
        }
        let runtime = self.browse.runtime.clone();
        let id = self.project.clone();
        self.failed = false;
        self.pending = Some(request(
            cx,
            move || containing_packs(&runtime, &id, offset),
            Self::receive,
        ));
        cx.notify();
    }

    fn append(&mut self, packs: Vec<ProjectSummary>) {
        let mut seen = self
            .items
            .iter()
            .map(|p| p.id.clone())
            .collect::<std::collections::BTreeSet<_>>();
        self.items
            .extend(packs.into_iter().filter(|p| seen.insert(p.id.clone())));
    }

    fn receive(&mut self, result: Result<PackPage, String>) {
        self.pending = None;
        match result {
            Ok(page) => {
                self.next = page.next;
                self.append(page.packs);
            }
            Err(error) => {
                self.failed = true;
                tracing::debug!(%error,"Could not list containing modpacks");
            }
        }
    }
}

impl Render for Packs {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let rows = self
            .items
            .iter()
            .enumerate()
            .map(|(index, item)| {
                v_flex()
                    .id(("pack", index))
                    .flex_none()
                    .child(self.browse.row(
                        Some(&item.id),
                        &item.name,
                        item.icon_url.as_deref(),
                        window,
                        cx,
                    ))
            })
            .collect::<Vec<_>>();
        let block =
            section("discover.related.packs", cx).debug_selector(|| "containing-packs".into());
        let mut block = block.when(!rows.is_empty(), |b| {
            b.child(
                v_flex()
                    .id("related-pack-list")
                    .max_h(px(280.))
                    .overflow_y_scrollbar()
                    .gap_1()
                    .children(rows),
            )
        });
        let count = if self.items.is_empty() { 4 } else { 1 };
        if self.pending.is_some() {
            let rows = related_placeholder("packs-loading", count, false, cx);
            return block.child(rows);
        }
        if self.failed {
            block = block.child(hint("discover.related.failed", cx));
        }
        let key = if self.failed {
            "home.launch.retry"
        } else {
            "discover.related.more"
        };
        if self.next.is_some() {
            return block.child(
                compact_secondary_button("related-packs-more", false, cx)
                    .debug_selector(|| "related-packs-more".into())
                    .label(tr(cx, key))
                    .on_click(cx.listener(|s, _, _, cx| s.load(cx))),
            );
        }
        block.when(self.items.is_empty(), |b| {
            b.child(hint("discover.related.no-packs", cx))
        })
    }
}
