// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::{Browser, BrowserItem, InstanceFolder};
use crate::{byte_size::byte_size, i18n::tr};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, AnyElement, App, ClickEvent, Context, ContextMenuExt, DesignIcon, Div, ElementId,
    FontWeight, Icon, IntoElement, Modifiers, ObjectFit, Scrollbar, Skeleton, SurfaceLevels,
    Window, div, h_flex, img,
    library::{self, Tone, button},
    open_quiet_dialog, px, uniform_list, v_flex,
};

fn row_height(section: InstanceFolder) -> axlauncher_ui::Pixels {
    px(match section {
        InstanceFolder::Files => 50.,
        InstanceFolder::Worlds => 92.,
        InstanceFolder::Screenshots => 212.,
        InstanceFolder::Logs => 62.,
    })
}

impl Browser {
    pub(super) fn log_layout(&self, window: &Window, cx: &Context<'_, Self>) -> Div {
        let width = (window.viewport_size().width * 0.23).clamp(px(165.), px(290.));
        h_flex()
            .gap_2()
            .flex_1()
            .min_h_0()
            .items_stretch()
            .child(
                v_flex()
                    .w(width)
                    .flex_shrink_0()
                    .child(self.entry_list(window, cx)),
            )
            .children(self.log.clone())
    }

    pub(super) fn entry_list(&self, window: &Window, cx: &Context<'_, Self>) -> Div {
        let width = f32::from(window.viewport_size().width) - 140.;
        let columns = match self.location.section() {
            InstanceFolder::Screenshots => (width / 245.).floor() as usize,
            InstanceFolder::Worlds => (width / 340.).floor() as usize,
            _ => 1,
        }
        .max(1);
        let count = self.visible.len().div_ceil(columns);
        let mut list = uniform_list(
            "browser-entries",
            count,
            cx.processor(move |panel, range: std::ops::Range<usize>, _, cx| {
                range.map(|row| panel.grid_row(row, columns, cx)).collect()
            }),
        )
        .track_scroll(&self.scroll)
        .size_full();
        if self.origin == InstanceFolder::Files {
            list.interactivity()
                .on_click(cx.listener(Self::click_file_background));
        }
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
                    .child(Scrollbar::vertical(&self.scroll).viewport_from_layout()),
            )
    }

    fn grid_row(&self, row: usize, columns: usize, cx: &Context<'_, Self>) -> AnyElement {
        let start = row * columns;
        let mut line = div()
            .h(row_height(self.location.section()) + px(8.))
            .grid()
            .grid_cols(u16::try_from(columns).unwrap_or(1))
            .gap_3()
            .w_full()
            .pb(px(8.))
            .pr_2();
        for &index in self.visible.iter().skip(start).take(columns) {
            line = line.child(self.item(index, cx));
        }
        line.into_any_element()
    }

    fn item(&self, index: usize, cx: &Context<'_, Self>) -> AnyElement {
        let item = &self.items[index];
        let section = self.location.section();
        let contents = match section {
            InstanceFolder::Screenshots => screenshot(item, cx),
            InstanceFolder::Worlds => world(item, cx),
            InstanceFolder::Files => file(item, cx),
            InstanceFolder::Logs => self.log_item(item, cx),
        };
        let entry = item.clone();
        let selected = self.selection.contains(index) || self.selected_log(item, cx);
        let hover = cx.theme().list_hover;
        let row = div()
            .id(ElementId::Name(
                format!("browser-entry:{}", item.path().display()).into(),
            ))
            .debug_selector(|| format!("browser-entry:{}", item.name()))
            .min_w_0()
            .w_full()
            .bg(if selected {
                cx.theme().list_active
            } else {
                library::surface(cx)
            })
            .rounded(px(13.))
            .overflow_hidden()
            .when(!selected, |row| row.hover(move |s| s.bg(hover)))
            .cursor_pointer()
            .child(contents);
        if self.origin == InstanceFolder::Files {
            return self.file_row(row, index, cx);
        }
        row.on_click(cx.listener(move |view, _, window, cx| view.activate(&entry, window, cx)))
            .into_any_element()
    }

    fn file_row(
        &self,
        row: axlauncher_ui::Stateful<Div>,
        index: usize,
        cx: &Context<'_, Self>,
    ) -> AnyElement {
        let panel = cx.weak_entity();
        let disabled = self.busy;
        row.on_click(cx.listener(move |view, event: &ClickEvent, window, cx| {
            cx.stop_propagation();
            view.click_file(index, event, window, cx);
        }))
        .context_menu(move |menu, _, cx| Self::file_menu(menu, &panel, index, disabled, cx))
        .into_any_element()
    }

    fn click_file_background(
        &mut self,
        _: &ClickEvent,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.focus.focus(window, cx);
        self.selection = super::files::Selection::default();
        cx.notify();
    }

    fn click_file(
        &mut self,
        index: usize,
        event: &ClickEvent,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let Some(item) = self.items.get(index).cloned() else {
            return;
        };
        self.focus.focus(window, cx);
        let modifiers = event.modifiers();
        self.selection.click(index, &self.visible, modifiers);
        if event.click_count() == 2 && modifiers == Modifiers::default() {
            self.activate(&item, window, cx);
        }
        cx.notify();
    }

    fn activate(&mut self, item: &BrowserItem, window: &mut Window, cx: &mut Context<'_, Self>) {
        match self.location.section() {
            InstanceFolder::Screenshots => preview(item, window, cx),
            InstanceFolder::Logs => self.select_log(item, cx),
            _ => match item.enter() {
                Some(child) => self.navigate(child, window, cx),
                None if axlauncher_lab::is_schematic(&item.path()) => {
                    cx.emit(super::OpenSchematic(item.path()))
                }
                None => cx.reveal_path(&item.path()),
            },
        }
    }
}

fn file(item: &BrowserItem, cx: &App) -> Div {
    let (glyph, size, arrow) = match item.size() {
        None => (
            DesignIcon::Folder,
            tr(cx, "browser.folder").to_owned(),
            DesignIcon::ChevronRight,
        ),
        Some(bytes) => (
            file_icon(item.name()),
            byte_size(bytes),
            DesignIcon::FolderOpen,
        ),
    };
    let muted = cx.theme().muted_foreground;
    h_flex()
        .h_full()
        .px_4()
        .gap_3()
        .child(
            Icon::new(glyph)
                .size(px(19.))
                .text_color(if item.size().is_none() {
                    cx.theme().foreground
                } else {
                    muted
                }),
        )
        .child(
            div()
                .min_w_0()
                .flex_1()
                .truncate()
                .text_sm()
                .child(item.name().to_owned()),
        )
        .child(div().w(px(86.)).text_xs().text_color(muted).child(size))
        .child(
            div()
                .w(px(124.))
                .text_xs()
                .text_color(muted)
                .child(item.modified()),
        )
        .child(Icon::new(arrow).size(px(15.)).text_color(muted))
}

fn file_icon(name: &str) -> DesignIcon {
    match name
        .rsplit('.')
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase()
        .as_str()
    {
        "jar" | "zip" | "gz" => DesignIcon::Package,
        "png" | "jpg" | "jpeg" | "webp" => DesignIcon::Image,
        "json" | "toml" | "properties" | "yaml" | "cfg" => DesignIcon::FileCode,
        _ => DesignIcon::FileText,
    }
}

fn world(item: &BrowserItem, cx: &App) -> Div {
    let icon = h_flex()
        .size(px(64.))
        .rounded(px(11.))
        .overflow_hidden()
        .justify_center()
        .bg(SurfaceLevels::current(cx).raised)
        .flex_shrink_0()
        .when(item.artwork().is_none(), |v| {
            v.child(
                Icon::new(DesignIcon::Globe)
                    .size(px(28.))
                    .text_color(cx.theme().muted_foreground),
            )
        })
        .children(item.artwork().map(|path| {
            img(path.to_owned())
                .size_full()
                .object_fit(ObjectFit::Cover)
        }));
    h_flex()
        .h_full()
        .gap_3()
        .px_3()
        .child(icon)
        .child(caption(item, cx))
        .child(
            Icon::new(DesignIcon::ChevronRight)
                .size(px(16.))
                .text_color(cx.theme().muted_foreground),
        )
}

fn caption(item: &BrowserItem, cx: &App) -> Div {
    v_flex()
        .gap_1()
        .flex_1()
        .min_w_0()
        .child(
            div()
                .truncate()
                .text_sm()
                .font_weight(FontWeight::SEMIBOLD)
                .child(item.name().to_owned()),
        )
        .child(
            h_flex()
                .gap_1()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child(Icon::new(DesignIcon::Clock).size(px(12.)))
                .child(item.modified()),
        )
}

fn screenshot(item: &BrowserItem, cx: &App) -> Div {
    v_flex()
        .p_1()
        .w_full()
        .h_full()
        .gap_2()
        .child(
            div()
                .w_full()
                .h(px(148.))
                .rounded(px(10.))
                .overflow_hidden()
                .bg(cx.theme().background)
                .child(img(item.path()).size_full().object_fit(ObjectFit::Cover)),
        )
        .child(
            h_flex().px_2().gap_2().child(caption(item, cx)).child(
                Icon::new(DesignIcon::Expand)
                    .size(px(15.))
                    .text_color(cx.theme().muted_foreground),
            ),
        )
}

fn preview(item: &BrowserItem, window: &mut Window, cx: &mut App) {
    let path = item.path();
    let name = item.name().to_owned();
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

pub(super) fn skeleton(section: InstanceFolder, cx: &App) -> Div {
    let columns = match section {
        InstanceFolder::Screenshots => 3,
        InstanceFolder::Worlds => 2,
        _ => 1,
    };
    div()
        .grid()
        .grid_cols(columns)
        .gap_2()
        .overflow_hidden()
        .children((0..6).map(|_| {
            Skeleton::new()
                .h(row_height(section))
                .rounded_xl()
                .bg(library::surface(cx))
        }))
}
