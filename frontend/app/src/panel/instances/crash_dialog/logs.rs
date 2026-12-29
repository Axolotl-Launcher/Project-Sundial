// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! A virtualized reader for the failed attempt's captured logs.

use super::tr;
use axlauncher_core::desktop::diagnostics::{LogLocation, LogPreview, RunReport};
use axlauncher_ui::kit::base::MotionReveal;
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, Anchor, AnyElement, App, Button, Context, DesignIcon, Disableable, Div, Entity,
    Icon, InputState, QuietMenuItem, Render, Scrollbar, Task, UniformListScrollHandle, Window, div,
    h_flex, library, motion, px, quiet_dropdown, secondary_button, uniform_list, v_flex,
};
use axlauncher_ui::{FocusHandle, KeyDownEvent, Modifiers, kit::base::actions::Cancel};
use std::{cell::Cell, rc::Rc, sync::Arc};

mod detail;
mod search;
mod source;
use source::{File, Hit, Lines};

const ROW_HEIGHT: axlauncher_ui::Pixels = px(24.);

type ShareButton = fn(Option<Arc<LogPreview>>, &App) -> Button;

pub(super) struct Reader {
    pub(super) guide_tab: Rc<Cell<usize>>,
    share: Option<ShareButton>,
    files: Vec<File>,
    selected: usize,
    input: Entity<InputState>,
    searching: bool,
    matches: Option<Vec<Hit>>,
    filter_task: Option<Task<()>>,
    copied: Option<Task<()>>,
    current: usize,
    anchor: Option<usize>,
    scroll: UniformListScrollHandle,
    filtered_scroll: UniformListScrollHandle,
}

impl Reader {
    pub(super) fn search_open(&self) -> bool {
        self.searching
    }

    pub(super) fn from_report(
        report: &Arc<RunReport>,
        share: ShareButton,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Self {
        let mut reader = Self::empty(window, cx);
        reader.share = Some(share);
        reader.loaded(File::snapshots(report), cx);
        reader
    }

    pub(super) fn preview(
        name: &str,
        text: String,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Self {
        let mut reader = Self::empty(window, cx);
        reader.loaded(vec![File::inline(name.to_owned(), text, None)], cx);
        reader
    }

    fn empty(window: &mut Window, cx: &mut Context<'_, Self>) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(tr(cx, "crash.search")));
        cx.subscribe(&input, |this, _, event, cx| this.input_changed(event, cx))
            .detach();
        Self {
            guide_tab: Rc::default(),
            share: None,
            files: Vec::new(),
            selected: 0,
            input,
            searching: false,
            matches: None,
            filter_task: None,
            copied: None,
            current: 0,
            anchor: None,
            scroll: UniformListScrollHandle::new(),
            filtered_scroll: UniformListScrollHandle::new(),
        }
    }

    fn loaded(&mut self, files: Vec<File>, cx: &mut Context<'_, Self>) {
        self.files = files;
        let selected = self
            .files
            .iter()
            .position(|file| file.evidence().is_some())
            .unwrap_or(0);
        self.select(selected, cx);
    }

    fn select(&mut self, selected: usize, cx: &mut Context<'_, Self>) {
        self.anchor = self.files.get(selected).and_then(File::evidence);
        self.open_file(selected, cx);
    }

    pub(super) fn reveal(&mut self, location: LogLocation, cx: &mut Context<'_, Self>) {
        if let Some(selected) = self
            .files
            .iter()
            .position(|file| file.name() == location.name)
        {
            // Other clues can be opened from either tab in the compact guide.
            self.guide_tab.set(0);
            self.anchor = location.line.checked_sub(1);
            self.searching = false;
            self.open_file(selected, cx);
        }
    }

    fn open_file(&mut self, selected: usize, cx: &mut Context<'_, Self>) {
        self.selected = selected;
        self.scroll_to_anchor();
        self.filter(cx);
        let Some(read) = self.files.get_mut(selected).and_then(File::take_reader) else {
            return;
        };
        let task = cx.background_spawn(async move { Arc::new(read()) });
        cx.spawn(async move |view, cx| {
            let lines = task.await;
            view.update(cx, |reader, cx| reader.ready(selected, lines, cx))
                .unwrap_or_else(
                    |error| tracing::debug!(%error, "Log reader closed during loading"),
                );
        })
        .detach();
    }

    fn ready(&mut self, index: usize, lines: Arc<Lines>, cx: &mut Context<'_, Self>) {
        self.files[index].cache(lines);
        // A late read may populate the cache, but must not change another log's results.
        if self.selected == index {
            self.scroll_to_anchor();
            self.filter(cx);
        }
    }

    fn toolbar(&self, cx: &Context<'_, Self>) -> Div {
        let select = cx.listener(|reader, index: &usize, _, cx| reader.select(*index, cx));
        let picker = source_picker(&self.files, self.selected, select, cx);
        let key = if Modifiers::secondary_key(cx).platform {
            "Cmd+F"
        } else {
            "Ctrl+F"
        };
        let (icon, label, shortcut) = if self.searching {
            (DesignIcon::X, tr(cx, "crash.close-search"), "Esc")
        } else {
            (DesignIcon::Search, tr(cx, "crash.search"), key)
        };
        let search = library::icon_button("crash-search", icon, label, cx)
            .tooltip(format!("{label} · {shortcut}"))
            .on_click(cx.listener(|reader, _, window, cx| reader.toggle_search(window, cx)));
        let (icon, label) = if self.copied.is_some() {
            (DesignIcon::Check, "crash.copied")
        } else if self.matches.is_some() || self.filter_task.is_some() {
            (DesignIcon::Copy, "crash.copy")
        } else {
            (DesignIcon::Copy, "crash.copy-all")
        };
        let copy = library::icon_button("crash-copy", icon, tr(cx, label), cx)
            .disabled(self.row_count() == 0)
            .on_click(cx.listener(|reader, _, _, cx| reader.copy_visible(cx)));
        h_flex()
            .gap_1()
            .flex_shrink_0()
            .child(div().flex_1().min_w_0().child(picker))
            .child(search)
            .child(copy)
    }

    fn lines(&self, cx: &Context<'_, Self>) -> Div {
        let area = div()
            .relative()
            .flex_1()
            .min_h_0()
            .w_full()
            .rounded_lg()
            .border_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().muted)
            .py_1()
            .debug_selector(|| "crash-log-area".into());
        if self.files[self.selected].lines().is_none() {
            return area.child(
                v_flex()
                    .px_3()
                    .py_1()
                    .gap_2()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child(tr(cx, "crash.preparing-log"))
                    .child(axlauncher_ui::Skeleton::new().w_full().h(px(12.))),
            );
        }
        if self.filter_task.is_some() {
            return area.child(axlauncher_ui::Skeleton::new().w_full().h(px(24.)));
        }
        if self.row_count() == 0 {
            return area.child(div().px_3().text_sm().child(tr(cx, "crash.no-matches")));
        }
        let scroll = self.active_scroll();
        let list = uniform_list(
            "crash-log-lines",
            self.row_count(),
            cx.processor(|reader, range: std::ops::Range<usize>, _, cx| {
                range.filter_map(|row| reader.line(row, cx)).collect()
            }),
        )
        .track_scroll(scroll)
        .size_full();
        area.child(list).child(
            div()
                .absolute()
                .right_0()
                .top_0()
                .bottom_0()
                .w(Scrollbar::width())
                .child(Scrollbar::vertical(scroll).viewport_from_layout()),
        )
    }
}

pub(super) fn shortcuts(
    body: Div,
    reader: Entity<Reader>,
    tab: Option<Rc<Cell<usize>>>,
    focus: &FocusHandle,
) -> Div {
    let search = reader.clone();
    let selected = tab.clone();
    let return_focus = focus.clone();
    let root = focus.clone();
    body.track_focus(focus)
        .capture_key_down(move |event: &KeyDownEvent, window, cx| {
            let key = &event.keystroke;
            if key.modifiers != Modifiers::secondary_key(cx) {
                return;
            }
            if key.key == "f" {
                search.update(cx, |reader, cx| reader.focus_search(window, cx));
            } else if key.key == "enter"
                && selected.as_ref().is_none_or(|tab| tab.get() == 0)
                && search.update(cx, Reader::show_match)
            {
                return_focus.focus(window, cx);
            } else {
                return;
            }
            window.refresh();
            cx.stop_propagation();
        })
        .on_action(move |_: &Cancel, window, cx| {
            if tab.as_ref().is_none_or(|tab| tab.get() == 0)
                && reader.update(cx, Reader::close_search)
            {
                root.focus(window, cx);
                window.refresh();
                cx.stop_propagation();
            } else {
                cx.propagate();
            }
        })
}

fn source_picker(
    files: &[File],
    selected: usize,
    select: impl Fn(&usize, &mut Window, &mut App) + 'static,
    cx: &App,
) -> AnyElement {
    let name = files[selected].name().to_owned();
    if files.len() == 1 {
        return div().truncate().text_sm().child(name).into_any_element();
    }
    let trigger = secondary_button("crash-source", false, cx)
        .icon(DesignIcon::ChevronDown)
        .label(name);
    let names = files
        .iter()
        .map(|file| file.name().to_owned())
        .collect::<Vec<_>>();
    let select = Rc::new(select);
    quiet_dropdown(trigger, Anchor::TopLeft, false, move |mut menu, _, _| {
        for (index, name) in names.iter().enumerate() {
            let select = select.clone();
            menu = menu.item(
                QuietMenuItem::new(name.clone())
                    .checked(index == selected)
                    .on_click(move |window, cx| select(&index, window, cx)),
            );
        }
        menu
    })
}

impl Render for Reader {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let body = v_flex()
            .size_full()
            .min_w_0()
            .gap_2()
            .debug_selector(|| "crash-reader".into());
        let Some(file) = self.files.get(self.selected) else {
            return body.child(tr(cx, "browser.empty-logs"));
        };
        let open = super::transition_progress("crash-filter-open", self.searching, window, cx);
        // Mount the focused input on the opening frame, even before it is visible.
        // A zero-progress reveal removes its descendants from the focus tree.
        let reveal = if self.searching {
            open.max(f32::EPSILON)
        } else {
            open
        };
        let controls = v_flex()
            .w_full()
            .flex_shrink_0()
            .child(self.toolbar(cx))
            .child(MotionReveal::new(
                "crash-filter",
                reveal,
                self.search_bar(cx).pt_2().opacity(open).into_any_element(),
            ));
        body.child(controls)
            .child(motion::slide_pane(
                self.lines(cx),
                "crash-log-source",
                self.selected,
            ))
            .child(
                h_flex()
                    .flex_shrink_0()
                    .gap_2()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(Icon::new(DesignIcon::ShieldCheck).size(px(15.)))
                    .child(div().flex_1().min_w_0().child(tr(cx, "crash.local")))
                    .when_some(self.share, |row, share| {
                        let log = file.lines().and_then(|lines| lines.snapshot());
                        row.child(share(log, cx))
                    }),
            )
    }
}

#[cfg(test)]
#[path = "../../../../../../tests/frontend/app/src/panel/instances/crash_dialog/logs.rs"]
mod tests;
