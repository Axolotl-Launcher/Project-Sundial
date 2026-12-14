// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! The project type filter: the kind tabs, the menu for further catalog
//! kinds, and their localized labels.

use std::rc::Rc;

use axlauncher_core::desktop::content_catalog::{ProjectKind, Provider, SearchScope};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    Anchor, AnyElement, App, Context, DesignIcon, Disableable, Entity, Icon, IndexPath,
    IntoElement, QuietMenu, QuietMenuItem, SelectEvent, SelectItem, SelectState, SharedString,
    Window, drawer_icon_button, h_flex, kind_tab, quiet_dropdown,
};

use super::{Discover, Mode, tr};

/// Kinds shown as tabs; other catalog kinds stay reachable from "more".
const PRIMARY_KINDS: [ProjectKind; 5] = [
    ProjectKind::Modpack,
    ProjectKind::Mod,
    ProjectKind::ResourcePack,
    ProjectKind::Shader,
    ProjectKind::DataPack,
];

type KindSelection = dyn Fn(&ProjectKind, &mut Window, &mut App);

pub(super) type KindPicker = Entity<SelectState<Vec<KindOption>>>;

#[derive(Clone)]
pub(super) struct KindOption(ProjectKind, &'static str);

impl SelectItem for KindOption {
    type Value = ProjectKind;

    fn title(&self) -> SharedString {
        self.1.into()
    }

    fn value(&self) -> &Self::Value {
        &self.0
    }
}

impl Discover {
    pub(super) fn new_kind_picker(
        scope: SearchScope,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> KindPicker {
        let options = kind_options(scope, cx);
        let default = options
            .iter()
            .position(|option| option.0 == ProjectKind::Modpack)
            .map(IndexPath::new);
        let picker = cx.new(|cx| SelectState::new(options, default, window, cx));
        cx.subscribe_in(&picker, window, Self::kind_confirmed)
            .detach();
        picker
    }

    pub(crate) fn refresh_kind_picker(&self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let options = kind_options(self.lookup_scope(), cx);
        let selected = self.kind(cx);
        let selected = options
            .iter()
            .find(|option| option.0 == selected)
            .map_or(ProjectKind::Modpack, |option| option.0);
        self.kind_picker.update(cx, |picker, cx| {
            picker.set_items(options, window, cx);
            picker.set_selected_value(&selected, window, cx);
        });
    }

    pub(super) fn kind(&self, cx: &App) -> ProjectKind {
        self.kind_picker
            .read(cx)
            .selected_value()
            .copied()
            .unwrap_or(ProjectKind::Modpack)
    }

    /// Switches the catalog to `kind` and searches again from the first page.
    pub(super) fn select_kind(
        &mut self,
        kind: ProjectKind,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if self.kind(cx) == kind {
            return;
        }
        self.kind_picker.update(cx, |picker, cx| {
            picker.set_selected_value(&kind, window, cx);
        });
        self.clear_results(cx);
        if self.mode == Mode::Search {
            self.submit(window, cx);
        }
    }

    fn kind_confirmed(
        &mut self,
        _: &KindPicker,
        event: &SelectEvent<Vec<KindOption>>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let SelectEvent::Confirm(Some(_)) = event else {
            return;
        };
        self.clear_results(cx);
        if self.mode == Mode::Search {
            self.submit(window, cx);
        }
    }

    pub(super) fn render_kinds(&self, cx: &Context<'_, Self>) -> AnyElement {
        if let Some(destinations) = self.render_destinations(cx) {
            return destinations;
        }
        let selected = self.kind(cx);
        let disabled =
            self.mode == Mode::Match || self.lookup_scope() == SearchScope::Only(Provider::BbsMc);
        let available: Vec<_> = ProjectKind::for_scope(self.lookup_scope()).collect();
        let tabs = PRIMARY_KINDS
            .into_iter()
            .filter(|kind| available.contains(kind))
            .map(|kind| self.kind_button(kind, kind == selected, disabled, cx));
        let more: Vec<_> = available
            .iter()
            .copied()
            .filter(|kind| !PRIMARY_KINDS.contains(kind))
            .collect();
        h_flex()
            .id("catalog-kind")
            .min_w_0()
            .overflow_hidden()
            .gap_1p5()
            .children(tabs)
            .children((!more.is_empty()).then(|| self.more_kinds(more, selected, cx)))
            .into_any_element()
    }

    fn kind_button(
        &self,
        kind: ProjectKind,
        selected: bool,
        disabled: bool,
        cx: &Context<'_, Self>,
    ) -> AnyElement {
        kind_tab(
            axlauncher_ui::ElementId::Name(format!("catalog-kind-{}", kind_slug(kind)).into()),
            kind_icon(kind),
            kind_label(kind, cx),
            selected,
            cx,
        )
        .disabled(disabled)
        .on_click(cx.listener(move |view, _, window, cx| view.select_kind(kind, window, cx)))
        .into_any_element()
    }

    fn more_kinds(
        &self,
        kinds: Vec<ProjectKind>,
        selected: ProjectKind,
        cx: &Context<'_, Self>,
    ) -> AnyElement {
        let current = kinds.contains(&selected);
        let label = if current {
            kind_label(selected, cx)
        } else {
            tr(cx, "discover.kind.more")
        };
        let select: Rc<KindSelection> = Rc::new(cx.listener(Self::choose_kind));
        let trigger = if current {
            kind_tab("catalog-kind-more", kind_icon(selected), label, true, cx)
        } else {
            drawer_icon_button("catalog-kind-more", DesignIcon::Ellipsis, label, cx)
        };
        quiet_dropdown(trigger, Anchor::TopLeft, false, move |menu, _, cx| {
            kinds_menu(menu, &kinds, selected, &select, cx)
        })
    }

    fn choose_kind(&mut self, kind: &ProjectKind, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.select_kind(*kind, window, cx);
    }
}

fn kind_options(scope: SearchScope, cx: &App) -> Vec<KindOption> {
    ProjectKind::for_scope(scope)
        .map(|kind| KindOption(kind, kind_label(kind, cx)))
        .collect()
}

pub(super) fn kind_label(kind: ProjectKind, cx: &App) -> &'static str {
    let key = match kind {
        ProjectKind::Mod => "discover.kind.mod",
        ProjectKind::Modpack => "discover.kind.modpack",
        ProjectKind::ResourcePack => "discover.kind.resource-pack",
        ProjectKind::Shader => "discover.kind.shader",
        ProjectKind::DataPack => "discover.kind.data-pack",
        ProjectKind::Plugin => "discover.kind.plugin",
        ProjectKind::World => "discover.kind.world",
        ProjectKind::Customization => "discover.kind.customization",
        ProjectKind::AddOn => "discover.kind.add-on",
    };
    tr(cx, key)
}

pub(super) fn kind_icon(kind: ProjectKind) -> Icon {
    Icon::new(match kind {
        ProjectKind::Modpack => DesignIcon::Package,
        ProjectKind::Mod => DesignIcon::Puzzle,
        ProjectKind::ResourcePack => DesignIcon::Layers,
        ProjectKind::Shader => DesignIcon::Sun,
        ProjectKind::DataPack => DesignIcon::FileCode,
        ProjectKind::Plugin
        | ProjectKind::World
        | ProjectKind::Customization
        | ProjectKind::AddOn => DesignIcon::Box,
    })
}

fn kind_slug(kind: ProjectKind) -> &'static str {
    match kind {
        ProjectKind::Mod => "mod",
        ProjectKind::Modpack => "modpack",
        ProjectKind::ResourcePack => "resource-pack",
        ProjectKind::Shader => "shader",
        ProjectKind::DataPack => "data-pack",
        ProjectKind::Plugin => "plugin",
        ProjectKind::World => "world",
        ProjectKind::Customization => "customization",
        ProjectKind::AddOn => "add-on",
    }
}

fn kinds_menu(
    mut menu: QuietMenu,
    kinds: &[ProjectKind],
    selected: ProjectKind,
    select: &Rc<KindSelection>,
    cx: &App,
) -> QuietMenu {
    for kind in kinds.iter().copied() {
        let select = select.clone();
        menu = menu.item(
            QuietMenuItem::new(kind_label(kind, cx))
                .icon(kind_icon(kind))
                .checked(kind == selected)
                .on_click(move |window, cx| select(&kind, window, cx)),
        );
    }
    menu
}
