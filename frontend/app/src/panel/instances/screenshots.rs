// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Cross-instance screenshot browser. Visible indices always refer to the current scan.
use super::{Instance, filters};
use crate::i18n::tr;
use axlauncher_core::desktop::instance_queries::screenshots::{self, Gallery, Screenshot};
use axlauncher_core::desktop::{
    bootstrap::DataRoot, events::DesktopEvents, instance_queries::BrowseError,
};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, App, Context, DesignIcon, Div, Entity, FontWeight, Icon, Image, ImageFormat,
    InputEvent, InputState, IntoElement, Label, PageLayout, Render, RenderImage, Task,
    VirtualListScrollHandle, Window, div, h_flex,
    library::{self, Tone, button},
    px, v_flex,
};
use std::sync::Arc;

mod batch;
mod card;
mod grid;
mod host;
mod hover;
mod marquee;
mod selection;
pub(super) mod thumbnails;
mod timeline;
mod viewer;

use timeline::Grouping;

type Decoded = Result<(Arc<Image>, Arc<RenderImage>), &'static str>;

// RenderImage bypasses GPUI's application-wide path and encoded-image asset caches.
pub(super) fn decode_png(
    reply: impl Future<Output = Result<Vec<u8>, BrowseError>> + Send + 'static,
    cx: &App,
) -> Task<Decoded> {
    let renderer = cx.svg_renderer();
    cx.background_spawn(async move {
        let bytes = reply.await.map_err(|error| {
            tracing::debug!(%error, "Screenshot unavailable");
            match error {
                BrowseError::Io(error) if error.kind() == std::io::ErrorKind::FileTooLarge => {
                    "screenshots.too-large"
                }
                _ => "screenshots.broken",
            }
        })?;
        let image = Arc::new(Image::from_bytes(ImageFormat::Png, bytes));
        let rendered = image.to_image_data(renderer).map_err(|error| {
            tracing::debug!(%error, "Could not decode screenshot");
            "screenshots.broken"
        })?;
        Ok((image, rendered))
    })
}

const CARD_RADIUS: axlauncher_ui::Pixels = px(12.);

#[derive(Clone, Copy, Default, PartialEq)]
enum Order {
    #[default]
    Newest,
    Oldest,
    Name,
}

struct OpenInstance(std::path::PathBuf);

impl axlauncher_ui::EventEmitter<OpenInstance> for Screenshots {}

pub(in crate::panel) struct Screenshots {
    events: DesktopEvents,
    paths: Option<DataRoot>,
    instances: Vec<Instance>,
    focus: axlauncher_ui::FocusHandle,
    input: Entity<InputState>,
    gallery: Gallery,
    thumbnails: Entity<thumbnails::Thumbnails>,
    hover: hover::HoverPreview,
    visible: Vec<usize>,
    timeline: timeline::Timeline,
    selection: selection::Selection,
    grouping: Grouping,
    order: Order,
    loading: Option<Task<()>>,
    failed: bool,
    busy: bool,
    scroll: VirtualListScrollHandle,
}

impl Screenshots {
    fn close(&mut self, cx: &mut Context<'_, Self>) {
        self.instances.clear();
        self.loading = None;
        self.gallery = Gallery::default();
        self.thumbnails = thumbnails::Thumbnails::new(cx);
        self.hover = hover::HoverPreview::default();
        self.visible.clear();
        self.selection = selection::Selection::default();
    }

    fn open(&mut self, instances: Vec<Instance>, cx: &mut Context<'_, Self>) {
        self.instances = instances;
        self.refresh_screenshots(cx);
    }

    fn at(&self, position: usize) -> Option<&Screenshot> {
        self.gallery.screenshots.get(*self.visible.get(position)?)
    }

    fn matches_shot(shot: &Screenshot, search: &str) -> bool {
        search.is_empty()
            || shot.name().to_lowercase().contains(search)
            || shot
                .instances()
                .any(|instance| instance.name().to_lowercase().contains(search))
    }

    fn filter(&mut self, cx: &App) {
        self.hover = hover::HoverPreview::default();
        self.selection = selection::Selection::default();
        let search = self.input.read(cx).value().trim().to_lowercase();
        let shots = &self.gallery.screenshots;
        self.visible = shots
            .iter()
            .enumerate()
            .filter_map(|(index, shot)| Self::matches_shot(shot, &search).then_some(index))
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
        self.timeline
            .arrange(&mut self.visible, shots, self.grouping, self.order);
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
            focus: cx.focus_handle(),
            input,
            gallery: Gallery::default(),
            thumbnails: thumbnails::Thumbnails::new(cx),
            hover: hover::HoverPreview::default(),
            visible: Vec::new(),
            timeline: timeline::Timeline::default(),
            selection: selection::Selection::default(),
            grouping: Grouping::default(),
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
        let reply = screenshots::scan(&self.events, self.instances.clone());
        self.failed = false;
        self.loading = Some(cx.spawn(async move |view, cx| {
            let result = reply.await;
            view.update(cx, |view, cx| view.screenshots_loaded(result, cx))
                .unwrap_or_else(|error| tracing::debug!(%error, "Screenshot gallery closed"));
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
        self.thumbnails = thumbnails::Thumbnails::new(cx);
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
        let grouping = filters::menu(
            "screenshots-grouping",
            match self.grouping {
                Grouping::Date => DesignIcon::CalendarDays,
                Grouping::Instance => DesignIcon::Boxes,
                Grouping::None => DesignIcon::Images,
            },
            self.grouping,
            [
                (Grouping::Date, "screenshots.date"),
                (Grouping::Instance, "screenshots.instance"),
                (Grouping::None, "screenshots.ungrouped"),
            ]
            .map(|(rule, key)| (rule, tr(cx, key).to_owned()))
            .to_vec(),
            cx.listener(|view, rule, _, cx| {
                view.grouping = *rule;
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
            .child(grouping)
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
