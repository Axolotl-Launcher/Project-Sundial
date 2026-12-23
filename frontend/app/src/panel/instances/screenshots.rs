// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Cross-instance screenshot browser. Visible indices always refer to the current scan.
use super::{Instance, filters};
use crate::i18n::tr;
use axlauncher_core::desktop::instance_queries::screenshots::{self, Gallery, Screenshot};
use axlauncher_core::desktop::{
    bootstrap::DataRoot,
    events::DesktopEvents,
    settings::{ScreenshotGroupEdit, SettingsSnapshot},
};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, App, Context, DesignIcon, Div, Entity, FontWeight, Icon, InputEvent, InputState,
    IntoElement, Label, PageLayout, Render, Task, VirtualListScrollHandle, Window, div, h_flex,
    library::{self, Tone, button},
    px, v_flex,
};

mod batch;
mod grid;
mod groups;
mod host;
mod marquee;
mod selection;
mod thumbnails;
mod timeline;
mod viewer;

const CARD_RADIUS: axlauncher_ui::Pixels = px(12.);

#[derive(Clone, Copy, Default, PartialEq)]
enum Order {
    #[default]
    Newest,
    Oldest,
    Name,
}

enum Request {
    OpenInstance(std::path::PathBuf),
    EditGroup(ScreenshotGroupEdit),
}

impl axlauncher_ui::EventEmitter<Request> for Screenshots {}

pub(in crate::panel) struct Screenshots {
    events: DesktopEvents,
    paths: Option<DataRoot>,
    instances: Vec<Instance>,
    settings: Option<SettingsSnapshot>,
    writable: bool,
    focus: axlauncher_ui::FocusHandle,
    input: Entity<InputState>,
    gallery: Gallery,
    thumbnails: thumbnails::Thumbnails,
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
    fn close(&mut self) {
        self.instances.clear();
        self.settings = None;
        self.loading = None;
        self.gallery = Gallery::default();
        self.thumbnails = thumbnails::Thumbnails::default();
        self.visible.clear();
        self.selection = selection::Selection::default();
    }

    fn open(
        &mut self,
        instances: Vec<Instance>,
        settings: Option<SettingsSnapshot>,
        writable: bool,
        cx: &mut Context<'_, Self>,
    ) {
        self.instances = instances;
        self.settings = settings;
        self.writable = writable;
        self.refresh_screenshots(cx);
    }

    fn group_saved(
        &mut self,
        settings: Option<SettingsSnapshot>,
        group: Option<String>,
        cx: &mut Context<'_, Self>,
    ) {
        self.settings = settings;
        self.group = group;
        self.filter_screenshots(cx);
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

    fn filter(&mut self, cx: &App) {
        let members = self
            .group
            .as_ref()
            .and_then(|name| self.settings.as_ref()?.screenshot_members(name));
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
            None
        } else if self.group.is_some() && self.visible.is_empty() {
            Some("screenshots.no-members")
        } else if self.visible.is_empty() {
            Some("library.no-results")
        } else {
            None
        }
    }
}

impl Screenshots {
    fn new(
        events: DesktopEvents,
        paths: Option<DataRoot>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Screenshots {
        let input =
            cx.new(|cx| InputState::new(window, cx).placeholder(tr(cx, "screenshots.search")));
        cx.subscribe(&input, Self::screenshot_search_changed)
            .detach();
        Self {
            events,
            paths,
            instances: Vec::new(),
            settings: None,
            writable: false,
            focus: cx.focus_handle(),
            input,
            gallery: Gallery::default(),
            thumbnails: thumbnails::Thumbnails::default(),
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

    pub(in crate::panel) fn refresh_language(&self, window: &mut Window, cx: &mut App) {
        self.input.update(cx, |input, cx| {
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
        self.scroll = VirtualListScrollHandle::new();
        self.filter(cx);
        cx.notify();
    }

    fn refresh_screenshots(&mut self, cx: &mut Context<'_, Self>) {
        if self.instance.as_ref().is_some_and(|key| {
            !self
                .instances
                .iter()
                .any(|entry| entry.preference_key() == *key)
        }) {
            self.instance = None;
        }
        let reply = screenshots::scan(&self.events, self.instances.clone());
        self.failed = false;
        self.loading = Some(cx.spawn(async move |view, cx| {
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
        self.loading = None;
        self.failed = result.is_err();
        let previous = self.selection_snapshot();
        self.thumbnails = thumbnails::Thumbnails::default();
        self.gallery = result.unwrap_or_else(|error| {
            tracing::warn!(%error, "Screenshot scan failed");
            Gallery::default()
        });
        self.filter(cx);
        self.restore_selection(previous);
        cx.notify();
    }

    fn empty_state(cx: &App) -> Div {
        let muted = cx.theme().muted_foreground;
        v_flex()
            .absolute()
            .inset_0()
            .items_center()
            .justify_center()
            .child(
                v_flex()
                    .debug_selector(|| "screenshots.empty".into())
                    .items_center()
                    .gap_2()
                    .child(
                        Icon::new(DesignIcon::Images)
                            .size(px(40.))
                            .text_color(muted),
                    )
                    .child(
                        div()
                            .mt_1()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(tr(cx, "screenshots.empty")),
                    )
                    .child(
                        div()
                            .text_sm()
                            .text_color(muted)
                            .child(tr(cx, "screenshots.empty-hint")),
                    ),
            )
    }

    fn screenshot_filters(&self, cx: &Context<'_, Self>) -> Div {
        let mut options = vec![(None, tr(cx, "screenshots.all").to_owned())];
        options.extend(
            self.instances
                .iter()
                .map(|entry| (Some(entry.preference_key()), entry.name().to_owned())),
        );
        let instances = filters::menu(
            "screenshots-instance",
            DesignIcon::Boxes,
            self.instance.clone(),
            options,
            cx.listener(|view, key, _, cx| {
                view.instance.clone_from(key);
                view.filter_screenshots(cx);
            }),
            cx,
        );
        let order = filters::menu(
            "screenshots-sort",
            DesignIcon::ArrowUpDown,
            self.order,
            [
                (Order::Newest, "screenshots.newest"),
                (Order::Oldest, "screenshots.oldest"),
                (Order::Name, "screenshots.name"),
            ]
            .map(|(order, key)| (order, tr(cx, key).to_owned()))
            .to_vec(),
            cx.listener(|view, order, _, cx| {
                view.order = *order;
                view.filter_screenshots(cx);
            }),
            cx,
        );
        library::tools(cx)
            .child(instances)
            .child(filters::search(&self.input, "screenshots.search", cx))
            .child(order)
    }
}

impl Render for Screenshots {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let layout = PageLayout::new(window);
        let compact = layout.content_width() < px(760.);
        let message = self.message();
        let empty = message.is_none() && self.gallery.screenshots.is_empty();
        let tools = h_flex()
            .gap_2()
            .justify_end()
            .when(!empty, |bar| {
                bar.child(
                    Label::new(self.visible.len().to_string())
                        .text_color(cx.theme().muted_foreground),
                )
                .child(div().flex_1())
                .child(self.group_bar(cx))
                .child(self.timeline_button(compact, cx))
            })
            .child(
                button("screenshots-refresh", Tone::Normal, cx)
                    .debug_selector(|| "screenshots-refresh".into())
                    .icon(DesignIcon::RefreshCw)
                    .accessibility_label(tr(cx, "content-index.refresh"))
                    .tooltip(tr(cx, "content-index.refresh"))
                    .when(compact, |button| button.px_0().w(px(36.)).flex_shrink_0())
                    .when(!compact, |button| {
                        button.label(tr(cx, "content-index.refresh"))
                    })
                    .on_click(cx.listener(|view, _, _, cx| view.refresh_screenshots(cx))),
            );
        let header = layout
            .header(tr(cx, "navigation.screenshots"), tools, cx)
            .when(!empty, |header| header.child(self.screenshot_filters(cx)));
        v_flex()
            .id("screenshots")
            .debug_selector(|| "screenshots-page".into())
            .relative()
            .size_full()
            .min_h_0()
            .track_focus(&self.focus)
            .when(!empty, |page| {
                page.on_key_down(cx.listener(Self::screenshot_key))
            })
            .when(empty, |page| page.child(Self::empty_state(cx)))
            .child(header)
            .when_some(message, |page, key| {
                page.child(
                    div()
                        .px(layout.inset())
                        .pb_3()
                        .debug_selector(move || key.into())
                        .child(Label::new(tr(cx, key)).text_color(cx.theme().muted_foreground)),
                )
            })
            .when(!self.visible.is_empty(), |page| {
                page.child(self.screenshot_grid(layout, cx))
            })
            .when(self.selection.active(), |page| {
                page.child(self.selection_tools(cx))
            })
    }
}
