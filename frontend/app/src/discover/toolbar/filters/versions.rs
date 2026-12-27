use axlauncher_core::desktop::events::DesktopEvents;
use axlauncher_core::desktop::launching::{self, MinecraftCatalog, MinecraftVersionKind};
use axlauncher_core::desktop::settings::DownloadOptions;
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, AnyElement, App, Button, ButtonVariants, Context, DismissEvent, Div, ElementId,
    Entity, EventEmitter, FocusHandle, Focusable, InputEvent, InputState, IntoElement,
    KeyDownEvent, Render, ScrollStrategy, SurfaceLevels, UniformListScrollHandle, Window,
    control_shadow, div, h_flex, px, search_input, secondary_button, title_popup_empty,
    uniform_list, v_flex,
};

use super::choices::{choice, hint, menu_surface};
use super::{CONTROL_HEIGHT, CONTROL_TEXT, tr};

pub(super) struct VersionPicked;

enum Catalog {
    Idle,
    Loading { _task: axlauncher_ui::Task<()> },
    Ready(MinecraftCatalog),
    Failed(String),
}

pub(super) struct VersionMenu {
    events: DesktopEvents,
    pub(super) selected: Option<String>,
    search: Entity<InputState>,
    snapshots: bool,
    catalog: Catalog,
    options: DownloadOptions,
    matches: Vec<String>,
    highlight: Option<usize>,
    scroll: UniformListScrollHandle,
}

impl EventEmitter<VersionPicked> for VersionMenu {}
impl EventEmitter<DismissEvent> for VersionMenu {}

impl Focusable for VersionMenu {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.search.focus_handle(cx)
    }
}

impl VersionMenu {
    pub(super) fn new(
        events: DesktopEvents,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Self {
        let search = cx.new(|cx| InputState::new(window, cx));
        cx.subscribe(&search, Self::search_event).detach();
        Self {
            events,
            selected: None,
            search,
            snapshots: false,
            catalog: Catalog::Idle,
            options: super::SettingsSnapshot::download_options(None),
            matches: Vec::new(),
            highlight: None,
            scroll: UniformListScrollHandle::new(),
        }
    }

    pub(super) fn configure(&mut self, options: DownloadOptions, cx: &mut Context<'_, Self>) {
        if self.options == options {
            return;
        }
        self.options = options;
        // Dropping a pending load prevents a previous source from replacing the new list.
        self.catalog = Catalog::Idle;
        self.matches.clear();
        self.highlight = None;
        cx.notify();
    }

    pub(super) fn open(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.search
            .update(cx, |search, cx| reset_search(search, window, cx));
        if let Catalog::Ready(catalog) = &self.catalog {
            self.snapshots = catalog
                .entries()
                .any(|(id, kind)| Some(id) == self.selected.as_deref() && is_snapshot(kind));
            self.filter(cx);
        } else if !matches!(self.catalog, Catalog::Loading { .. }) {
            self.load(cx);
        }
    }

    fn load(&mut self, cx: &mut Context<'_, Self>) {
        let reply = launching::minecraft_versions(&self.events, self.options.clone());
        let task = cx.spawn(async move |menu, cx| {
            let result = reply.await.map_err(|error| error.to_string());
            menu.update(cx, |menu, cx| menu.loaded(result, cx))
                .unwrap_or_else(|error| tracing::debug!(%error, "Discover version menu closed"));
        });
        self.catalog = Catalog::Loading { _task: task };
        cx.notify();
    }

    fn loaded(&mut self, result: Result<MinecraftCatalog, String>, cx: &mut Context<'_, Self>) {
        self.catalog = match result {
            Ok(catalog) if catalog.is_empty() => {
                Catalog::Failed(tr(cx, "instances.create.minecraft.empty").into())
            }
            Ok(catalog) => Catalog::Ready(catalog),
            Err(error) => Catalog::Failed(error),
        };
        self.filter(cx);
    }

    fn search_event(
        &mut self,
        _: Entity<InputState>,
        event: &InputEvent,
        cx: &mut Context<'_, Self>,
    ) {
        match event {
            InputEvent::Change => self.filter(cx),
            InputEvent::PressEnter {
                secondary: false,
                shift: false,
            } => self.pick_highlighted(cx),
            _ => {}
        }
    }

    fn pick_highlighted(&mut self, cx: &mut Context<'_, Self>) {
        if let Some(index) = self.highlight {
            self.pick(self.matches.get(index).cloned(), cx);
        }
    }

    fn filter(&mut self, cx: &mut Context<'_, Self>) {
        let Catalog::Ready(catalog) = &self.catalog else {
            cx.notify();
            return;
        };
        let query = self.search.read(cx).value();
        self.matches = matching_versions(catalog, self.snapshots, &query);
        self.highlight = if query.trim().is_empty() {
            self.matches
                .iter()
                .position(|id| Some(id) == self.selected.as_ref())
        } else {
            (!self.matches.is_empty()).then_some(0)
        };
        self.scroll
            .scroll_to_item(self.highlight.unwrap_or(0), ScrollStrategy::Top);
        cx.notify();
    }

    fn key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<'_, Self>) {
        if !self.search.focus_handle(cx).is_focused(window) || self.matches.is_empty() {
            return;
        }
        let last = self.matches.len() - 1;
        let index = match event.keystroke.key.as_str() {
            "down" => self.highlight.map_or(0, |index| (index + 1).min(last)),
            "up" => self.highlight.map_or(last, |index| index.saturating_sub(1)),
            _ => return,
        };
        cx.stop_propagation();
        self.highlight = Some(index);
        self.scroll.scroll_to_item(index, ScrollStrategy::Nearest);
        cx.notify();
    }

    fn pick(&mut self, version: Option<String>, cx: &mut Context<'_, Self>) {
        if self.selected != version {
            self.selected = version;
            cx.emit(VersionPicked);
        }
        cx.emit(DismissEvent);
    }

    fn channels(&self, cx: &Context<'_, Self>) -> Div {
        let channels = [
            (false, "discover.channel.release"),
            (true, "discover.filter.snapshot"),
        ];
        h_flex()
            .debug_selector(|| "discover-version-channel".into())
            .my_1()
            .h(CONTROL_HEIGHT)
            .p(px(3.))
            .rounded_full()
            .bg(axlauncher_ui::DiscoverColors::current(cx).track)
            .children(channels.map(|(snapshots, key)| self.channel_button(snapshots, key, cx)))
    }

    fn channel_button(&self, snapshots: bool, key: &'static str, cx: &Context<'_, Self>) -> Button {
        let active = snapshots == self.snapshots;
        Button::new(key)
            .ghost()
            .flex_1()
            .h(px(28.))
            .rounded_full()
            .text_size(CONTROL_TEXT)
            .when(active, |button| {
                button
                    .bg(SurfaceLevels::current(cx).card)
                    .shadow(control_shadow(cx))
            })
            .toggled(active)
            .label(tr(cx, key))
            .on_click(cx.listener(move |menu, _, window, cx| {
                menu.snapshots = snapshots;
                menu.filter(cx);
                menu.search.focus_handle(cx).focus(window, cx);
            }))
    }

    fn row(&self, index: usize, cx: &Context<'_, Self>) -> Option<Button> {
        let id = self.matches.get(index)?.clone();
        let selected = self.selected.as_ref() == Some(&id);
        let key = ElementId::Name(format!("discover-version-{id}").into());
        let row = choice(key, &id, None, selected, cx)
            .when(self.highlight == Some(index), |row| {
                row.bg(cx.theme().secondary_hover)
            })
            .on_click(cx.listener(move |menu, _, _, cx| menu.pick(Some(id.clone()), cx)));
        Some(row)
    }

    fn results(&self, window: &Window, cx: &Context<'_, Self>) -> AnyElement {
        match &self.catalog {
            Catalog::Idle | Catalog::Loading { .. } => {
                title_popup_empty(tr(cx, "discover.download-dialog.loading-versions"), cx)
                    .into_any_element()
            }
            Catalog::Failed(error) => {
                let retry = secondary_button("discover-version-retry", false, cx)
                    .rounded_full()
                    .label(tr(cx, "discover.retry-versions"))
                    .on_click(cx.listener(|menu, _, _, cx| menu.load(cx)));
                v_flex()
                    .gap_2()
                    .p_2()
                    .child(
                        div()
                            .text_sm()
                            .text_color(cx.theme().muted_foreground)
                            .child(error.clone()),
                    )
                    .child(retry)
                    .into_any_element()
            }
            Catalog::Ready(_) if self.matches.is_empty() => {
                title_popup_empty(tr(cx, "discover.filter.no-versions"), cx).into_any_element()
            }
            Catalog::Ready(_) => self.version_list(window, cx),
        }
    }

    fn version_list(&self, window: &Window, cx: &Context<'_, Self>) -> AnyElement {
        let height = (window.viewport_size().height * 0.28).min(px(204.));
        uniform_list(
            "discover-version-results",
            self.matches.len(),
            cx.processor(|menu, range: std::ops::Range<usize>, _, cx| {
                range
                    .filter_map(|index| menu.row(index, cx))
                    .collect::<Vec<_>>()
            }),
        )
        .track_scroll(&self.scroll)
        .w_full()
        .h(height.min(CONTROL_HEIGHT * self.matches.len()))
        .into_any_element()
    }
}

impl Render for VersionMenu {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let search = search_input(&self.search, true, false, cx)
            .id("discover-version-search")
            .h(CONTROL_HEIGHT)
            .rounded_full()
            .cleanable(true)
            .aria_label(tr(cx, "discover.filter.search-version"));
        let clear = choice(
            "discover-any-version",
            tr(cx, "library.versions"),
            None,
            self.selected.is_none(),
            cx,
        )
        .on_click(cx.listener(|menu, _, _, cx| menu.pick(None, cx)));
        menu_surface(cx)
            .id("discover-version-menu")
            .on_key_down(cx.listener(Self::key_down))
            .child(search)
            .child(self.channels(cx))
            .child(clear)
            .child(self.results(window, cx))
            .child(hint("discover.filter.version-hint", cx))
    }
}

fn reset_search(search: &mut InputState, window: &mut Window, cx: &mut Context<'_, InputState>) {
    search.set_placeholder(tr(cx, "discover.filter.search-version"), window, cx);
    if !search.value().is_empty() {
        search.set_value("", window, cx);
    }
}

fn is_snapshot(kind: MinecraftVersionKind) -> bool {
    matches!(
        kind,
        MinecraftVersionKind::Snapshot
            | MinecraftVersionKind::PreRelease
            | MinecraftVersionKind::ReleaseCandidate
    )
}

fn matching_versions(catalog: &MinecraftCatalog, snapshots: bool, query: &str) -> Vec<String> {
    let query = query.trim().to_ascii_lowercase();
    catalog
        .entries()
        .filter(|(id, kind)| {
            let channel = if snapshots {
                is_snapshot(*kind)
            } else {
                matches!(kind, MinecraftVersionKind::Release)
            };
            channel && (query.is_empty() || id.to_ascii_lowercase().contains(&query))
        })
        .map(|(id, _)| id.to_owned())
        .collect()
}

#[cfg(test)]
#[path = "../../../../../../tests/frontend/app/src/discover/toolbar/filters/versions.rs"]
mod tests;
