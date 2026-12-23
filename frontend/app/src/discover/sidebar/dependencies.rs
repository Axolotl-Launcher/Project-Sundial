// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Version-specific catalogue relationships. Expanding a row reads one additional level.

use super::{Browse, hint, related_placeholder, request, section_surface, tr};
use crate::i18n::interpolate;
use axlauncher_core::desktop::content_catalog::{
    ProjectDetails, RelatedProject, RelationKind, VersionSummary, indirect_relations,
    related_projects,
};
use axlauncher_ui::{
    ActiveTheme, Anchor, App, Button, ButtonVariants, Context, DesignIcon, Div, Hsla, IntoElement,
    QuietMenuItem, Render, ScrollableElement, Sizable, Task, Window, compact_secondary_button, div,
    drawer_icon_button, drawer_section, h_flex, prelude::*, px, quiet_dropdown, v_flex,
};

mod browser;
mod graph;
mod releases;
use releases::Release;

pub(in crate::discover) struct Dependencies {
    browse: Browse,
    root: graph::Project,
    versions: Vec<Release>,
    notice: Option<&'static str>,
    selected: usize,
    rows: Vec<RelatedProject>,
    pending: Option<Task<()>>,
    failed: bool,
    expanded: Option<Expansion>,
}

type Children = Option<(String, Vec<RelatedProject>)>;

struct Expansion {
    index: usize,
    result: Option<Result<Children, String>>,
    _task: Task<()>,
}

impl Dependencies {
    pub(super) fn new(
        details: &ProjectDetails,
        browse: Browse,
        cx: &mut Context<'_, Self>,
    ) -> Self {
        let (versions, notice) = releases::initial(details);
        let mut list = Self {
            browse,
            root: graph::Project {
                id: Some(details.project.id.clone()),
                name: crate::discover::project_labels::primary_name(&details.project, cx)
                    .to_owned(),
                icon_url: details.project.icon_url.clone(),
            },
            versions,
            notice,
            selected: 0,
            rows: Vec::new(),
            pending: None,
            failed: false,
            expanded: None,
        };
        list.select(0, cx);
        list
    }

    pub(super) fn include_page(
        &mut self,
        project: &str,
        page: &[VersionSummary],
        cx: &mut Context<'_, Self>,
    ) {
        let start = self.versions.len();
        releases::append(&mut self.versions, project, page);
        if self.versions.len() == start {
            return;
        }
        if start == 0 {
            self.notice = None;
            self.select(0, cx);
        } else {
            cx.notify();
        }
    }

    fn select(&mut self, index: usize, cx: &mut Context<'_, Self>) {
        let Some(version) = self.versions.get(index) else {
            return;
        };
        self.expanded = None;
        self.selected = index;
        self.rows.clear();
        self.failed = false;
        self.pending = None;
        if !version.links.is_empty() {
            let source = self.browse.provider;
            let runtime = self.browse.runtime.clone();
            let links = version.links.clone();
            self.pending = Some(request(
                cx,
                move || related_projects(&runtime, source, links),
                Self::receive,
            ));
        }
        cx.notify();
    }

    fn receive(&mut self, result: Result<Vec<RelatedProject>, String>) {
        self.pending = None;
        match result {
            Ok(items) => self.rows = items,
            Err(error) => {
                tracing::debug!(%error,"Could not load project dependencies");
                self.failed = true;
            }
        }
    }

    fn toggle(&mut self, index: usize, cx: &mut Context<'_, Self>) {
        if self.expanded.take().is_some_and(|e| e.index == index) {
            return cx.notify();
        }
        let Some(item) = self.rows.get(index) else {
            return;
        };
        let target = self.versions[self.selected].target.clone();
        let link = item.relation.clone();
        let source = self.browse.provider;
        let runtime = self.browse.runtime.clone();
        let task = request(
            cx,
            move || indirect_relations(&runtime, source, link, target),
            Self::receive_children,
        );
        self.expanded = Some(Expansion {
            index,
            result: None,
            _task: task,
        });
        cx.notify();
    }

    fn receive_children(&mut self, result: Result<Children, String>) {
        if let Some(expansion) = &mut self.expanded {
            expansion.result = Some(result);
        }
    }

    fn open_browser(&self, window: &mut Window, cx: &mut App) {
        let version = &self.versions[self.selected];
        let mut graph = graph::Graph::new(self.root.clone(), version, &self.rows);
        if let Some(expansion) = &self.expanded
            && let Some(Ok(children)) = &expansion.result
        {
            graph.restore(&self.rows[expansion.index], children);
        }
        browser::open(graph, self.browse.clone(), version, window, cx);
    }

    fn menu(&self, cx: &Context<'_, Self>) -> impl IntoElement + use<> {
        let selected = self.selected;
        let labels = self.versions.iter().map(Release::label).collect::<Vec<_>>();
        let owner = cx.weak_entity();
        let trigger = compact_secondary_button("dependency-release", false, cx)
            .debug_selector(|| "dependency-release".into())
            .label(self.versions[selected].number.clone())
            .tooltip(labels[selected].clone())
            .w_full()
            .min_w_0()
            .overflow_hidden()
            .icon(DesignIcon::ChevronDown);
        release_menu(trigger, labels, selected, owner)
    }

    fn entry(
        &self,
        index: usize,
        item: &RelatedProject,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> impl IntoElement + use<> {
        let expansion = self.expanded.as_ref().filter(|e| e.index == index);
        let expanded = expansion.is_some();
        let can_expand = item.id.is_some()
            && item.relation.kind != RelationKind::Incompatible
            && (self.versions[self.selected].target.is_some()
                || item.relation.version_id.is_some());
        let key = if expanded {
            "discover.related.collapse"
        } else {
            "discover.related.expand"
        };
        let label = interpolate(tr(cx, key), &[("name", &item.name)]);
        let toggle = Button::new(("toggle-relation", index))
            .debug_selector(move || format!("dependency-toggle:{index}"))
            .ghost()
            .small()
            .size_5()
            .p_0()
            .icon(if expanded {
                DesignIcon::ChevronDown
            } else {
                DesignIcon::ChevronRight
            })
            .accessibility_label(label)
            .on_click(cx.listener(move |list, _, _, cx| list.toggle(index, cx)));
        let row = h_flex()
            .min_w_0()
            .gap_1()
            .child(
                div()
                    .w_5()
                    .flex_shrink_0()
                    .children(can_expand.then_some(toggle)),
            )
            .child(self.browse.row(
                item.id.as_deref(),
                &item.name,
                item.icon_url.as_deref(),
                window,
                cx,
            ))
            .child(badge(item.relation.kind, cx));
        v_flex()
            .id(("dependency", index))
            .flex_none()
            .gap_1()
            .child(row)
            .children(expansion.map(|exp| branch(&self.browse, exp, window, cx)))
    }
}

fn branch(browse: &Browse, expansion: &Expansion, window: &mut Window, cx: &mut App) -> Div {
    let branch = v_flex()
        .ml_2()
        .pl_3()
        .gap_1()
        .border_l_1()
        .border_color(cx.theme().border);
    let (number, items) = match &expansion.result {
        None => return branch.child(related_placeholder("children-loading", 2, true, cx)),
        Some(Err(_)) => return branch.child(hint("discover.related.failed", cx)),
        Some(Ok(None)) => return branch.child(hint("discover.related.no-match", cx)),
        Some(Ok(Some(value))) => value,
    };
    let version = div()
        .text_xs()
        .truncate()
        .text_color(cx.theme().muted_foreground)
        .child(number.clone());
    let rows = items
        .iter()
        .enumerate()
        .map(|(index, child)| {
            h_flex()
                .id(("child", index))
                .min_w_0()
                .gap_1()
                .child(browse.row(
                    child.id.as_deref(),
                    &child.name,
                    child.icon_url.as_deref(),
                    window,
                    cx,
                ))
                .child(badge(child.relation.kind, cx))
        })
        .collect::<Vec<_>>();
    branch
        .child(version)
        .when(rows.is_empty(), |b| {
            b.child(hint("discover.related.empty", cx))
        })
        .children(rows)
}

impl Render for Dependencies {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let label = tr(cx, "discover.graph.title");
        let header = drawer_section(tr(cx, "discover.download-dialog.dependencies"), None, cx)
            .when(!self.rows.is_empty(), |header| {
                header.child(
                    drawer_icon_button("dependency-browser", DesignIcon::Network, label, cx)
                        .debug_selector(|| "dependency-browser".into())
                        .on_click(cx.listener(|list, _, window, cx| list.open_browser(window, cx))),
                )
            });
        let block = section_surface(cx)
            .child(header)
            .debug_selector(|| "project-relations".into());
        if self.versions.is_empty() {
            return block.child(hint("discover.related.unavailable", cx));
        }
        let block = block
            .child(self.menu(cx))
            .children(self.versions[self.selected].context().map(|text| {
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(text)
            }))
            .children(self.notice.map(|key| hint(key, cx)));
        if self.pending.is_some() {
            let rows = related_placeholder("dependencies-loading", 3, true, cx);
            return block.child(rows);
        }
        if self.failed {
            return block.child(hint("discover.related.failed", cx)).child(
                compact_secondary_button("retry-dependencies", false, cx)
                    .label(tr(cx, "home.launch.retry"))
                    .on_click(cx.listener(|list, _, _, cx| list.select(list.selected, cx))),
            );
        }
        if self.rows.is_empty() {
            return block.child(hint("discover.related.empty", cx));
        }
        let rows = self
            .rows
            .iter()
            .enumerate()
            .map(|(i, item)| self.entry(i, item, window, cx))
            .collect::<Vec<_>>();
        block.child(
            v_flex()
                .id(("dependency-list", self.selected))
                .max_h(px(296.))
                .overflow_y_scrollbar()
                .gap_1()
                .children(rows),
        )
    }
}

fn style(kind: RelationKind, cx: &App) -> (&'static str, Hsla) {
    let theme = cx.theme();
    match kind {
        RelationKind::Required => ("discover.related.required", theme.success),
        RelationKind::Optional => ("discover.related.optional", theme.muted_foreground),
        RelationKind::Embedded => ("discover.related.embedded", theme.link),
        RelationKind::Incompatible => ("discover.related.incompatible", theme.danger),
        RelationKind::Tool => ("discover.related.tool", theme.muted_foreground),
        RelationKind::Included => ("discover.related.included", theme.link),
    }
}

fn badge(kind: RelationKind, cx: &App) -> Div {
    let (key, color) = style(kind, cx);
    div()
        .flex_shrink_0()
        .text_xs()
        .px_1p5()
        .py_0p5()
        .rounded_full()
        .text_color(color)
        .bg(color.opacity(0.12))
        .child(tr(cx, key))
}

fn release_menu(
    trigger: Button,
    labels: Vec<String>,
    selected: usize,
    owner: axlauncher_ui::WeakEntity<Dependencies>,
) -> impl IntoElement + use<> {
    quiet_dropdown(
        trigger,
        Anchor::TopLeft,
        labels.len() == 1,
        move |menu, _, _| {
            let menu = menu.scrollable(true).max_h(px(300.));
            labels.iter().enumerate().fold(menu, |menu, (i, label)| {
                menu.item(release_option(owner.clone(), label, i, selected))
            })
        },
    )
}

fn release_option(
    owner: axlauncher_ui::WeakEntity<Dependencies>,
    label: &str,
    index: usize,
    selected: usize,
) -> QuietMenuItem {
    QuietMenuItem::new(label.to_owned())
        .checked(index == selected)
        .on_click(move |_, cx| {
            if owner.update(cx, |list, cx| list.select(index, cx)).is_err() {
                tracing::debug!("Release menu outlived the sidebar");
            }
        })
}

#[cfg(all(test, debug_assertions))]
#[path = "../../../../../tests/frontend/app/src/discover/sidebar/dependencies.rs"]
mod tests;
