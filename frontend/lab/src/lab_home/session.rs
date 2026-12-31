// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_ui::{AnyElement, App, Context, Entity, IntoElement, Render, WeakEntity, div};

pub(super) struct ToolSession<T> {
    active: Option<Entity<T>>,
    closing: Option<WeakEntity<T>>,
    requested: bool,
}

impl<T: Render + 'static> ToolSession<T> {
    pub(super) fn new() -> Self {
        Self {
            active: None,
            closing: None,
            requested: false,
        }
    }

    pub(super) fn update_active(
        &self,
        cx: &mut App,
        update: impl FnOnce(&mut T, &mut Context<'_, T>),
    ) {
        if let Some(view) = &self.active {
            view.update(cx, update);
        }
    }

    #[cfg(test)]
    pub(super) fn active(&self) -> Option<WeakEntity<T>> {
        self.active.as_ref().map(Entity::downgrade)
    }

    pub(super) fn request(&mut self) {
        self.requested = true;
    }

    pub(super) fn page(
        &mut self,
        cx: &mut App,
        create: impl FnOnce(&mut App) -> Entity<T>,
        open: impl FnOnce(&mut T, &mut Context<'_, T>),
    ) -> AnyElement {
        if std::mem::take(&mut self.requested) {
            let previous = self.closing.take().and_then(|previous| previous.upgrade());
            let view = self
                .active
                .get_or_insert_with(|| previous.unwrap_or_else(|| create(cx)));
            view.update(cx, open);
        }
        self.active
            .clone()
            .map_or_else(|| div().into_any_element(), IntoElement::into_any_element)
    }

    pub(super) fn close(&mut self, cx: &mut App, close: impl FnOnce(&mut T, &mut Context<'_, T>)) {
        self.requested = false;
        if let Some(active) = self.active.take() {
            active.update(cx, close);
            self.closing = Some(active.downgrade());
        }
    }
}
