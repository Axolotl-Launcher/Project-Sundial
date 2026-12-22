// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Cross-instance screenshot browser. Visible indices always refer to the current scan.
use super::{RootView, filters};
use crate::i18n::tr;
use axlauncher_core::desktop::instance_queries::screenshots::{self, Gallery, Screenshot};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, AnyElement, App, Context, DesignIcon, Div, ElementId, Entity, InputEvent,
    InputState, IntoElement, Label, ObjectFit, PageLayout, Task, VirtualListScrollHandle, Window,
    div, h_flex, img,
    library::{self, Tone, button},
    open_quiet_dialog, px, v_flex,
};

mod batch;
mod groups;
mod marquee;
mod selection;
mod timeline;
mod viewer;

#[derive(Clone, Copy, Default, PartialEq)]
enum Order {
    #[default]
    Newest,
    Oldest,
    Name,
}

pub(in crate::panel) struct Screenshots {
    focus: axlauncher_ui::FocusHandle,
    input: Entity<InputState>,
    gallery: Gallery,
    visible: Vec<usize>,
    timeline: timeline::Timeline,
    selection: selection::Selection,
    group: Option<String>,
    instance: Option<String>,
    order: Order,
    loading: Option<Task<()>>,
    failed: bool,
    busy: bool,
    scroll: VirtualListScrollHandle,
}

impl Screenshots {
    pub(in crate::panel) fn close(&mut self) {
        self.loading = None;
        self.gallery = Gallery::default();
        self.visible.clear();
        self.selection = selection::Selection::default();
    }

    fn at(&self, position: usize) -> Option<&Screenshot> {
        self.gallery.screenshots.get(*self.visible.get(position)?)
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

    fn filter(
        &mut self,
        settings: Option<&axlauncher_core::desktop::settings::SettingsSnapshot>,
        cx: &App,
    ) {
        let members = self
            .group
            .as_ref()
            .and_then(|name| settings?.screenshot_groups().get(name));
        if members.is_none() {
            self.group = None;
        }
        self.selection = selection::Selection::default();
        let search = self.input.read(cx).value().trim().to_lowercase();
        let shots = &self.gallery.screenshots;
        self.visible = shots
            .iter()
            .enumerate()
            .filter(|(_, shot)| members.is_none_or(|keys| keys.contains(&shot.key())))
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
        self.timeline.arrange(&mut self.visible, shots, self.order);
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
        } else if self.group.is_some() && self.visible.is_empty() {
            Some("screenshots.no-members")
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
            focus: cx.focus_handle(),
            input,
            gallery: Gallery::default(),
            visible: Vec::new(),
            timeline: timeline::Timeline::default(),
            selection: selection::Selection::default(),
            group: None,
            instance: None,
            order: Order::default(),
            loading: None,
            failed: false,
            busy: false,
            scroll: VirtualListScrollHandle::new(),
        }
    }

    pub(in crate::panel) fn refresh_screenshot_language(&self, window: &mut Window, cx: &mut App) {
        self.screenshots.input.update(cx, |input, cx| {
            input.set_placeholder(tr(cx, "screenshots.search"), window, cx);
        });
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
        self.screenshots.scroll = VirtualListScrollHandle::new();
        self.screenshots.filter(self.settings.as_ref(), cx);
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
        state.filter(self.settings.as_ref(), cx);
        cx.notify();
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
        let compact = layout.content_width() < px(760.);
        let tools = h_flex()
            .gap_2()
            .child(
                Label::new(self.screenshots.visible.len().to_string())
                    .text_color(cx.theme().muted_foreground),
            )
            .child(div().flex_1())
            .child(self.group_bar(cx))
            .child(self.timeline_button(compact, cx))
            .child(
                button("screenshots-refresh", Tone::Normal, cx)
                    .debug_selector(|| "screenshots-refresh".into())
                    .icon(DesignIcon::RefreshCw)
                    .accessibility_label(tr(cx, "content-index.refresh"))
                    .tooltip(tr(cx, "content-index.refresh"))
                    .when(!compact, |button| {
                        button.label(tr(cx, "content-index.refresh"))
                    })
                    .on_click(cx.listener(|view, _, _, cx| view.refresh_screenshots(cx))),
            );
        let header = layout
            .header(tr(cx, "navigation.screenshots"), tools, cx)
            .child(self.screenshot_filters(cx));
        v_flex()
            .id("screenshots")
            .size_full()
            .min_h_0()
            .track_focus(&self.screenshots.focus)
            .on_key_down(cx.listener(Self::screenshot_key))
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
            .when(self.screenshots.selection.active(), |page| {
                page.child(self.screenshots.selection_tools(self, cx))
            })
            .into_any_element()
    }
}

fn card(
    shot: &Screenshot,
    position: usize,
    state: &Screenshots,
    cx: &Context<'_, RootView>,
) -> AnyElement {
    let selected = state.instance.as_deref();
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
        .child(div().truncate().text_sm().child(name))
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
        .child(img(path).size_full().object_fit(ObjectFit::Cover))
        .child(caption)
        .child(state.selection_toggle(position, cx))
        .on_click(cx.listener(move |view, event, window, cx| {
            view.click_screenshot(position, event, window, cx);
        }))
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
