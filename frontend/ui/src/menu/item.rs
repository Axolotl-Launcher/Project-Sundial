// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::rc::Rc;

use crate::{AnyElement, App, ElementId, Icon, SharedString, Window};

pub(super) type ClickHandler = Rc<dyn Fn(&mut Window, &mut App)>;

pub(super) enum Leading {
    Icon(Box<Icon>),
    Artwork(Box<dyn Fn(&App) -> AnyElement>),
}

pub struct QuietMenuItem {
    pub(super) id: Option<ElementId>,
    pub(super) label: SharedString,
    pub(super) subtitle: Option<SharedString>,
    pub(super) leading: Option<Leading>,
    pub(super) checked: Option<bool>,
    pub(super) danger: bool,
    pub(super) disabled: bool,
    pub(super) pinned: bool,
    pub(super) on_click: Option<ClickHandler>,
}

impl QuietMenuItem {
    pub fn new(label: impl Into<SharedString>) -> Self {
        Self {
            id: None,
            label: label.into(),
            subtitle: None,
            leading: None,
            checked: None,
            danger: false,
            disabled: false,
            pinned: false,
            on_click: None,
        }
    }

    pub fn id(mut self, id: impl Into<ElementId>) -> Self {
        self.id = Some(id.into());
        self
    }

    pub fn subtitle(mut self, subtitle: impl Into<SharedString>) -> Self {
        self.subtitle = Some(subtitle.into());
        self
    }

    pub fn pinned(mut self, pinned: bool) -> Self {
        self.pinned = pinned;
        self
    }

    pub fn icon(mut self, icon: impl Into<Icon>) -> Self {
        self.leading = Some(Leading::Icon(Box::new(icon.into())));
        self
    }

    pub fn artwork(mut self, render: impl Fn(&App) -> AnyElement + 'static) -> Self {
        self.leading = Some(Leading::Artwork(Box::new(render)));
        self
    }

    pub fn checked(mut self, checked: bool) -> Self {
        self.checked = Some(checked);
        self
    }

    pub fn danger(mut self, danger: bool) -> Self {
        self.danger = danger;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn on_click(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }

    pub(super) fn is_interactive(&self) -> bool {
        !self.disabled
    }

    pub(super) fn matches_query(&self, query: &str) -> bool {
        if self.pinned || query.is_empty() {
            return true;
        }
        let query = query.to_lowercase();
        self.label.to_lowercase().contains(&query)
            || self
                .subtitle
                .as_ref()
                .is_some_and(|subtitle| subtitle.to_lowercase().contains(&query))
    }
}

pub(super) enum MenuEntry {
    Section(SharedString),
    Separator,
    Item(Box<QuietMenuItem>),
}
