use axlauncher_core::desktop::content_catalog::SearchFilters;
use axlauncher_core::desktop::events::DesktopEvents;
use axlauncher_core::desktop::settings::{DownloadOptions, SettingsSnapshot};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, Anchor, AnyElement, App, Button, ButtonVariants, Context, DesignIcon, Disableable,
    Entity, FontWeight, IntoElement, PageLayout, Pixels, SharedString, SurfaceLevels, Window,
    control_shadow, div, h_flex, px, quiet_view_popover,
};

use super::{CAPTION_TEXT, CONTROL_HEIGHT, CONTROL_TEXT};
use crate::discover::{Discover, ProjectKind, project_labels::loader_label, tr};

mod choices;
mod versions;

use choices::{Change, ChoiceMenu, Choices};
use versions::{VersionMenu, VersionPicked};

const LOADERS: [&str; 4] = ["fabric", "neoforge", "forge", "quilt"];
const TAGS: [(&str, &str); 10] = [
    ("adventure", "discover.category.adventure"),
    ("lightweight", "discover.category.lightweight"),
    ("technology", "discover.category.technology"),
    ("magic", "discover.category.magic"),
    ("quests", "discover.category.quests"),
    ("multiplayer", "discover.category.multiplayer"),
    ("challenging", "discover.category.challenging"),
    ("combat", "discover.category.combat"),
    ("kitchen-sink", "discover.category.kitchen-sink"),
    ("optimization", "discover.category.optimization"),
];

fn supports_loaders(kind: ProjectKind) -> bool {
    matches!(kind, ProjectKind::Modpack | ProjectKind::Mod)
}

fn available_tags(
    kind: ProjectKind,
) -> impl Iterator<Item = (usize, (&'static str, &'static str))> {
    TAGS.into_iter()
        .enumerate()
        .filter(move |(_, (slug, _))| match kind {
            ProjectKind::Modpack => true,
            ProjectKind::Mod => {
                matches!(*slug, "adventure" | "technology" | "magic" | "optimization")
            }
            ProjectKind::ResourcePack => *slug == "combat",
            _ => false,
        })
}

pub(in crate::discover) struct Filters {
    versions: Entity<VersionMenu>,
    loader: Option<&'static str>,
    tags: [bool; TAGS.len()],
}

impl Filters {
    fn selected_tags(&self, kind: ProjectKind) -> impl Iterator<Item = &'static str> {
        available_tags(kind).filter_map(|(index, (slug, _))| self.tags[index].then_some(slug))
    }

    pub(in crate::discover) fn query(
        &self,
        kind: ProjectKind,
        instance_target: bool,
        cx: &App,
    ) -> SearchFilters {
        SearchFilters {
            version: if instance_target {
                None
            } else {
                self.versions.read(cx).selected.clone()
            },
            loader: if instance_target || !supports_loaders(kind) {
                None
            } else {
                self.loader
            },
            tags: self.selected_tags(kind).collect(),
        }
    }

    pub(in crate::discover) fn selected_loader(
        &self,
        kind: Option<ProjectKind>,
        instance: Option<&[String]>,
    ) -> Option<&'static str> {
        if kind.is_some_and(|kind| !supports_loaders(kind)) {
            return None;
        }
        let Some(loaders) = instance else {
            return self.loader;
        };
        let [loader] = loaders else {
            return None;
        };
        LOADERS
            .into_iter()
            .find(|slug| loader.eq_ignore_ascii_case(slug))
    }
}

impl Discover {
    pub(in crate::discover) fn new_filters(
        events: DesktopEvents,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Filters {
        let versions = cx.new(|cx| VersionMenu::new(events, window, cx));
        cx.subscribe_in(
            &versions,
            window,
            |view, _, _: &VersionPicked, window, cx| {
                view.filters_changed(window, cx);
            },
        )
        .detach();
        Filters {
            versions,
            loader: None,
            tags: [false; TAGS.len()],
        }
    }

    pub(crate) fn set_filter_options(&mut self, options: DownloadOptions, cx: &mut App) {
        self.filters
            .versions
            .update(cx, |menu, cx| menu.configure(options, cx));
    }

    fn filters_changed(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.clear_results(cx);
        self.submit(window, cx);
    }

    fn change_filter(&mut self, change: &Change, window: &mut Window, cx: &mut Context<'_, Self>) {
        match *change {
            Change::Loader(loader)
                if self.search_target().is_none() && self.filters.loader != loader =>
            {
                self.filters.loader = loader
            }
            Change::Tag(index, checked) if self.filters.tags[index] != checked => {
                self.filters.tags[index] = checked
            }
            _ => return,
        }
        self.filters_changed(window, cx);
    }

    pub(super) fn render_filters(
        &self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let kind = self.toolbar_kind(cx);
        let mut space = FilterSpace {
            window,
            remaining: PageLayout::new(window, cx).content_width(),
        };
        let mut row = h_flex()
            .id("discover-filters")
            .w_full()
            .flex_shrink_0()
            .flex_wrap()
            .gap(axlauncher_ui::TOOLBAR_GAP)
            .child(self.version_filter(&mut space, cx));
        if supports_loaders(kind) {
            row = row.child(self.loader_filter(&mut space, cx));
        }
        if let Some((summary, active)) = self.instance_filter_summary(cx) {
            space.reserve(summary.clone().into(), MENU_EXTRA);
            row = row.child(self.render_instance_filter(summary, active, cx));
        }
        let menu = available_tags(kind).next().map(|_| {
            space.remaining -= DIVIDER_WIDTH;
            self.tag_menu(kind, &mut space, cx)
        });
        let compact = space.reserve_actions(self.sort_label(cx));
        let chips = available_tags(kind).map_while(|(index, (slug, key))| {
            let label = tr(cx, key);
            space.reserve(label.into(), TAG_EXTRA);
            (space.remaining >= px(0.)).then(|| self.tag_chip(index, slug, label, cx))
        });
        if let Some(menu) = menu {
            row = row
                .child(div().mx_1().w_px().h_5().bg(cx.theme().border))
                .children(chips)
                .child(menu);
        }
        row.child(self.render_trailing(compact, cx))
            .into_any_element()
    }

    fn tag_chip(
        &self,
        index: usize,
        slug: &'static str,
        label: &'static str,
        cx: &Context<'_, Self>,
    ) -> Button {
        let selected = self.filters.tags[index];
        pill(slug, selected, cx)
            .label(label)
            .toggled(selected)
            .on_click(cx.listener(move |view, _, window, cx| {
                view.change_filter(&Change::Tag(index, !selected), window, cx)
            }))
    }

    fn version_filter(&self, space: &mut FilterSpace<'_>, cx: &Context<'_, Self>) -> AnyElement {
        let id = "discover-version-filter";
        let version = self.filters.versions.read(cx).selected.as_deref();
        if let Some((_, target)) = self.search_target() {
            return trigger(id, DesignIcon::Box, target.minecraft(), true, space, cx)
                .disabled(true)
                .into_any_element();
        }
        let label = version.unwrap_or_else(|| tr(cx, "library.versions"));
        let button = trigger(id, DesignIcon::Box, label, version.is_some(), space, cx);
        let menu = self.filters.versions.clone();
        quiet_view_popover(
            id,
            Anchor::TopLeft,
            move |_, _| button.into_any_element(),
            move |window, cx| {
                menu.update(cx, |menu, cx| menu.open(window, cx));
                menu.clone()
            },
        )
    }

    fn loader_filter(&self, space: &mut FilterSpace<'_>, cx: &Context<'_, Self>) -> AnyElement {
        let id = "discover-loader-filter";
        let all = tr(cx, "library.loaders");
        if let Some((_, target)) = self.search_target() {
            let loaders = target
                .loaders()
                .iter()
                .map(|loader| loader_label(loader))
                .collect::<Vec<_>>();
            let label = loaders.join(tr(cx, "discover.list-separator"));
            let current = (!loaders.is_empty()).then_some(label.as_str());
            return trigger(
                id,
                DesignIcon::Puzzle,
                current.unwrap_or(all),
                current.is_some(),
                space,
                cx,
            )
            .disabled(true)
            .into_any_element();
        }
        let selected = self.filters.loader;
        let label = selected.map_or(all, loader_label);
        let button = trigger(id, DesignIcon::Puzzle, label, selected.is_some(), space, cx);
        ChoiceMenu::popup(
            id,
            button,
            Choices::Loader(selected),
            cx.listener(Self::change_filter),
        )
    }

    fn tag_menu(
        &self,
        kind: ProjectKind,
        space: &mut FilterSpace<'_>,
        cx: &Context<'_, Self>,
    ) -> AnyElement {
        let id = "discover-all-tags";
        let count = self.filters.selected_tags(kind).count();
        let label = tr(cx, "discover.filter.tags");
        let label: SharedString = if count > 0 {
            format!("{label} · {count}").into()
        } else {
            label.into()
        };
        space.reserve(label.clone(), MENU_EXTRA);
        let button = pill(id, count > 0, cx)
            .when(count == 0, |button| {
                button
                    .bg(cx.theme().transparent)
                    .text_color(cx.theme().muted_foreground)
            })
            .label(label)
            .dropdown_caret(true);
        ChoiceMenu::popup(
            id,
            button,
            Choices::Tags(kind, self.filters.tags),
            cx.listener(Self::change_filter),
        )
    }
}

const TAG_EXTRA: Pixels = px(32.);
const MENU_EXTRA: Pixels = px(56.);
const TRIGGER_EXTRA: Pixels = px(78.);
const DIVIDER_WIDTH: Pixels = px(9.);
const FILTER_LABEL_TEXT: Pixels = px(14.);

struct FilterSpace<'a> {
    window: &'a Window,
    remaining: Pixels,
}

impl FilterSpace<'_> {
    fn reserve_actions(&mut self, sort: &'static str) -> bool {
        let toggle = (axlauncher_ui::BUTTON_HEIGHT + axlauncher_ui::LAYOUT_INSET) * 2.;
        self.remaining -= toggle + CONTROL_HEIGHT + axlauncher_ui::TOOLBAR_GAP * 3.;
        let available = self.remaining;
        self.reserve(sort.into(), TRIGGER_EXTRA);
        if self.remaining >= px(0.) {
            return false;
        }
        self.remaining = available - CONTROL_HEIGHT;
        true
    }

    fn reserve(&mut self, label: SharedString, extra: Pixels) {
        let mut style = self.window.text_style();
        style.font_weight = FontWeight::SEMIBOLD;
        let run = style.to_run(label.len());
        let line = self
            .window
            .text_system()
            .shape_line(label, FILTER_LABEL_TEXT, &[run], None);
        self.remaining -= line.width.ceil() + extra;
    }
}

fn trigger(
    id: &'static str,
    icon: DesignIcon,
    label: &str,
    selected: bool,
    space: &mut FilterSpace<'_>,
    cx: &App,
) -> Button {
    let label: SharedString = label.to_owned().into();
    space.reserve(label.clone(), TRIGGER_EXTRA);
    pill(id, selected, cx)
        .when(!selected, |button| {
            button.bg(SurfaceLevels::current(cx).card)
        })
        .shadow(control_shadow(cx))
        .font_weight(FontWeight::SEMIBOLD)
        .icon(icon)
        .label(label)
        .dropdown_caret(true)
}

fn pill(id: &'static str, selected: bool, cx: &App) -> Button {
    let colors = axlauncher_ui::DiscoverColors::current(cx);
    Button::new(id)
        .ghost()
        .h(CONTROL_HEIGHT)
        .rounded_full()
        .px_3()
        .icon_size(px(14.))
        .content_gap(px(8.))
        .text_size(FILTER_LABEL_TEXT)
        .text_color(if selected {
            colors.selected_text
        } else {
            colors.body
        })
        .bg(if selected {
            colors.selected
        } else {
            colors.surface
        })
        .debug_selector(move || id.into())
}

#[cfg(test)]
#[path = "../../../../../tests/frontend/app/src/discover/toolbar/filters.rs"]
mod tests;
