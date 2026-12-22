// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Cross-instance screenshot browser. Visible indices always refer to the current scan.
use super::{RootView, filters};
use crate::i18n::tr;
use axlauncher_core::desktop::instance_queries::screenshots::{self, Gallery, Screenshot};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, AnyElement, App, Context, DesignIcon, Div, ElementId, Entity, InputEvent,
    InputState, IntoElement, Label, ObjectFit, PageLayout, Scrollbar, Task,
    UniformListScrollHandle, Window, div, h_flex, img,
    library::{self, Tone, button},
    open_quiet_dialog, px, uniform_list, v_flex,
};

#[derive(Clone, Copy, Default, PartialEq)]
enum Order {
    #[default]
    Newest,
    Oldest,
    Name,
}

pub(in crate::panel) struct Screenshots {
    input: Entity<InputState>,
    gallery: Gallery,
    visible: Vec<usize>,
    instance: Option<String>,
    order: Order,
    loading: Option<Task<()>>,
    failed: bool,
    scroll: UniformListScrollHandle,
}

impl Screenshots {
    pub(in crate::panel) fn close(&mut self) {
        self.loading = None;
        self.gallery = Gallery::default();
        self.visible.clear();
    }

    fn matches_shot(&self, shot: &Screenshot, search: &str) -> bool {
        let file_matches = search.is_empty() || shot.name().to_lowercase().contains(search);
        shot.instances().any(|entry| {
            self.instance
                .as_ref()
                .is_none_or(|key| *key == entry.preference_key())
                && (file_matches || entry.name().to_lowercase().contains(search))
        })
    }

    fn filter(&mut self, cx: &App) {
        let search = self.input.read(cx).value().trim().to_lowercase();
        let shots = &self.gallery.screenshots;
        self.visible = shots
            .iter()
            .enumerate()
            .filter_map(|(index, shot)| self.matches_shot(shot, &search).then_some(index))
            .collect();
        self.visible.sort_by(|a, b| {
            let (left, right) = (&shots[*a], &shots[*b]);
            match self.order {
                Order::Newest => right.modified().cmp(&left.modified()),
                Order::Oldest => left.modified().cmp(&right.modified()),
                Order::Name => left.name().cmp(right.name()),
            }
            .then_with(|| left.name().cmp(right.name()))
        });
        self.scroll = UniformListScrollHandle::new();
    }

    fn message(&self) -> Option<&'static str> {
        if self.failed {
            Some("screenshots.failed")
        } else if self.loading.is_some() {
            Some("screenshots.loading")
        } else if !self.gallery.skipped.is_empty() {
            Some("screenshots.partial")
        } else if self.gallery.screenshots.is_empty() {
            Some("screenshots.empty")
        } else if self.visible.is_empty() {
            Some("library.no-results")
        } else {
            None
        }
    }
}

impl RootView {
    pub(in crate::panel) fn new_screenshots(
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Screenshots {
        let input =
            cx.new(|cx| InputState::new(window, cx).placeholder(tr(cx, "screenshots.search")));
        cx.subscribe(&input, Self::screenshot_search_changed)
            .detach();
        Screenshots {
            input,
            gallery: Gallery::default(),
            visible: Vec::new(),
            instance: None,
            order: Order::default(),
            loading: None,
            failed: false,
            scroll: UniformListScrollHandle::new(),
        }
    }

    fn screenshot_search_changed(
        &mut self,
        _: Entity<InputState>,
        event: &InputEvent,
        cx: &mut Context<'_, Self>,
    ) {
        if matches!(event, InputEvent::Change) {
            self.filter_screenshots(cx);
        }
    }

    fn filter_screenshots(&mut self, cx: &mut Context<'_, Self>) {
        self.screenshots.filter(cx);
        cx.notify();
    }

    pub(in crate::panel) fn refresh_screenshots(&mut self, cx: &mut Context<'_, Self>) {
        let instances: Vec<_> = self.instances.entries().cloned().collect();
        if self
            .screenshots
            .instance
            .as_ref()
            .is_some_and(|key| !instances.iter().any(|entry| entry.preference_key() == *key))
        {
            self.screenshots.instance = None;
        }
        let reply = screenshots::scan(&self.events, instances);
        self.screenshots.failed = false;
        self.screenshots.loading = Some(cx.spawn(async move |view, cx| {
            let result = reply.await;
            view.update(cx, |view, cx| view.screenshots_loaded(result, cx))
                .unwrap_or_else(|error| tracing::debug!(%error, "Screenshot center closed"));
        }));
        cx.notify();
    }

    fn screenshots_loaded(
        &mut self,
        result: Result<Gallery, axlauncher_core::desktop::instance_queries::BrowseError>,
        cx: &mut Context<'_, Self>,
    ) {
        let state = &mut self.screenshots;
        state.loading = None;
        state.failed = result.is_err();
        state.gallery = result.unwrap_or_else(|error| {
            tracing::warn!(%error, "Screenshot scan failed");
            Gallery::default()
        });
        self.filter_screenshots(cx);
    }

    fn screenshot_filters(&self, cx: &Context<'_, Self>) -> Div {
        let mut options = vec![(None, tr(cx, "screenshots.all").to_owned())];
        options.extend(
            self.instances
                .entries()
                .map(|entry| (Some(entry.preference_key()), entry.name().to_owned())),
        );
        let instances = filters::menu(
            "screenshots-instance",
            DesignIcon::Boxes,
            self.screenshots.instance.clone(),
            options,
            cx.listener(|view, key, _, cx| {
                view.screenshots.instance.clone_from(key);
                view.filter_screenshots(cx);
            }),
            cx,
        );
        let order = filters::menu(
            "screenshots-sort",
            DesignIcon::ArrowUpDown,
            self.screenshots.order,
            [
                (Order::Newest, "screenshots.newest"),
                (Order::Oldest, "screenshots.oldest"),
                (Order::Name, "screenshots.name"),
            ]
            .map(|(order, key)| (order, tr(cx, key).to_owned()))
            .to_vec(),
            cx.listener(|view, order, _, cx| {
                view.screenshots.order = *order;
                view.filter_screenshots(cx);
            }),
            cx,
        );
        library::tools(cx)
            .child(instances)
            .child(filters::search(
                &self.screenshots.input,
                "screenshots.search",
                cx,
            ))
            .child(order)
    }

    pub(in crate::panel) fn render_screenshots(
        &self,
        window: &Window,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let layout = PageLayout::new(window);
        let tools = h_flex()
            .gap_2()
            .child(
                Label::new(self.screenshots.visible.len().to_string())
                    .text_color(cx.theme().muted_foreground),
            )
            .child(div().flex_1())
            .child(
                button("screenshots-refresh", Tone::Normal, cx)
                    .debug_selector(|| "screenshots-refresh".into())
                    .icon(DesignIcon::RefreshCw)
                    .label(tr(cx, "content-index.refresh"))
                    .on_click(cx.listener(|view, _, _, cx| view.refresh_screenshots(cx))),
            );
        let header = layout
            .header(tr(cx, "navigation.screenshots"), tools, cx)
            .child(self.screenshot_filters(cx));
        v_flex()
            .id("screenshots")
            .size_full()
            .min_h_0()
            .on_key_down(cx.listener(|view, event, window, cx| {
                filters::shortcut(event, &view.screenshots.input, window, cx)
            }))
            .child(header)
            .when_some(self.screenshots.message(), |page, key| {
                page.child(
                    div()
                        .px(layout.inset())
                        .pb_3()
                        .debug_selector(move || key.into())
                        .child(Label::new(tr(cx, key)).text_color(cx.theme().muted_foreground)),
                )
            })
            .when(!self.screenshots.visible.is_empty(), |page| {
                page.child(self.screenshot_grid(layout, cx))
            })
            .into_any_element()
    }

    fn screenshot_grid(&self, layout: PageLayout, cx: &Context<'_, Self>) -> Div {
        let width = f32::from(layout.content_width());
        let columns = ((width / 258.).floor() as usize).max(1);
        let count = self.screenshots.visible.len().div_ceil(columns);
        let list = uniform_list(
            "screenshots-grid",
            count,
            cx.processor(move |view, range: std::ops::Range<usize>, _, cx| {
                range
                    .map(|row| view.screenshot_row(row, columns, layout, cx))
                    .collect()
            }),
        )
        .track_scroll(&self.screenshots.scroll)
        .size_full();
        div()
            .relative()
            .flex_1()
            .min_h_0()
            .w_full()
            .child(list)
            .child(
                div()
                    .absolute()
                    .right_0()
                    .top_0()
                    .bottom_0()
                    .w(Scrollbar::width())
                    .child(Scrollbar::vertical(&self.screenshots.scroll).viewport_from_layout()),
            )
    }

    fn screenshot_row(
        &self,
        row: usize,
        columns: usize,
        layout: PageLayout,
        cx: &App,
    ) -> AnyElement {
        let width = (f32::from(layout.content_width()) + 12.) / columns as f32 - 12.;
        let state = &self.screenshots;
        let cards = state
            .visible
            .iter()
            .skip(row * columns)
            .take(columns)
            .filter_map(|i| state.gallery.screenshots.get(*i))
            .map(|shot| card(shot, state.instance.as_deref(), cx));
        div()
            .grid()
            .grid_cols(u16::try_from(columns).unwrap_or(1))
            .w_full()
            .h(px(width * 9. / 16. + 12.))
            .px(layout.inset())
            .pb(px(12.))
            .gap(px(12.))
            .children(cards)
            .into_any_element()
    }
}

fn card(shot: &Screenshot, selected: Option<&str>, cx: &App) -> AnyElement {
    let instance = shot
        .instances()
        .find(|entry| selected.is_some_and(|key| entry.preference_key() == key))
        .unwrap_or_else(|| shot.instance());
    let path = shot.path();
    let name = shot.name().to_owned();
    let caption = v_flex()
        .absolute()
        .bottom_0()
        .w_full()
        .px_3()
        .py_2()
        .bg(library::surface(cx).opacity(0.94))
        .invisible()
        .group_hover("screenshot", |s| s.visible())
        .child(div().truncate().text_sm().child(name.clone()))
        .child(
            div()
                .truncate()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child(instance.name().to_owned()),
        );
    div()
        .id(ElementId::Name(shot.key().into()))
        .debug_selector(|| format!("screenshot:{}", shot.name()))
        .group("screenshot")
        .relative()
        .size_full()
        .min_w_0()
        .min_h_0()
        .rounded(px(12.))
        .overflow_hidden()
        .bg(library::surface(cx))
        .cursor_pointer()
        .child(img(path.clone()).size_full().object_fit(ObjectFit::Cover))
        .child(caption)
        .on_click(move |_, window, cx| preview(path.clone(), name.clone(), window, cx))
        .into_any_element()
}

pub(super) fn preview(path: std::path::PathBuf, name: String, window: &mut Window, cx: &mut App) {
    open_quiet_dialog(window, cx, move |dialog, window, cx| {
        let size = window.viewport_size();
        let reveal = path.clone();
        dialog
            .width((size.width - px(72.)).min(px(1280.)))
            .title(name.clone())
            .child(
                div()
                    .w_full()
                    .debug_selector(|| "instance-shot-preview".into())
                    .h((size.height - px(220.)).max(px(100.)))
                    .bg(cx.theme().background)
                    .rounded_lg()
                    .overflow_hidden()
                    .child(img(path.clone()).size_full().object_fit(ObjectFit::Contain)),
            )
            .child(
                h_flex().justify_end().child(
                    button("reveal-shot", Tone::Normal, cx)
                        .icon(DesignIcon::FolderOpen)
                        .label(tr(cx, "content-index.reveal"))
                        .on_click(move |_, _, cx| cx.reveal_path(&reveal)),
                ),
            )
    });
}
