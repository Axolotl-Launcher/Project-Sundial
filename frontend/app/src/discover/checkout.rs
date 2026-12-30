// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! The install review as a full-screen page that grows out of the selection
//! capsule. Closing it keeps the pending list; only installing writes files.

use axlauncher_core::desktop::content::ProjectRef;
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    AnyElement, Context, Entity, IntoElement, Subscription, Window, div, expand_from_capsule,
    motion, page_scroll,
};

use crate::content_cart::review::{Review, ReviewEvent};

use super::Discover;

/// The open review and whether it is shrinking back into the capsule.
pub(super) struct Checkout {
    review: Entity<Review>,
    closing: bool,
    _events: Subscription,
}

impl Discover {
    /// Expands the capsule into a review of the pending selection.
    pub(super) fn review_pending(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let Some(review) = self.pending_review(window, cx) else {
            return;
        };
        let events = cx.subscribe_in(&review, window, Self::checkout_event);
        self.dismiss_preview(cx);
        self.presentation.selection_open = false;
        self.checkout = Some(Checkout {
            review,
            closing: false,
            _events: events,
        });
        cx.notify();
    }

    pub(super) fn checkout_open(&self) -> bool {
        self.checkout
            .as_ref()
            .is_some_and(|checkout| !checkout.closing)
    }

    fn checkout_event(
        &mut self,
        _: &Entity<Review>,
        event: &ReviewEvent,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        match event {
            ReviewEvent::Close => self.close_checkout(cx),
            ReviewEvent::Remove(project) => self.remove_from_checkout(project, window, cx),
        }
    }

    /// Shrinks the review back into the capsule. A plan being handed to the
    /// installer keeps the page open until the task is admitted.
    pub(super) fn close_checkout(&mut self, cx: &mut Context<'_, Self>) {
        let Some(checkout) = &mut self.checkout else {
            return;
        };
        if checkout.closing || checkout.review.read(cx).is_installing() {
            return;
        }
        if cx.reduce_motion() {
            self.checkout = None;
        } else {
            checkout.closing = true;
        }
        cx.notify();
    }

    fn drop_closed_checkout(&mut self, cx: &mut Context<'_, Self>) {
        if self
            .checkout
            .as_ref()
            .is_some_and(|checkout| checkout.closing)
        {
            self.checkout = None;
            cx.notify();
        }
    }

    /// Takes a project out of the pending list and reviews what remains;
    /// removing the last one returns to browsing.
    fn remove_from_checkout(
        &mut self,
        project: &ProjectRef,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.change_cart(cx, |cart, key| cart.remove(key, project));
        let roots = self
            .cart_key()
            .map(|key| self.pending_roots(&key))
            .unwrap_or_default();
        if roots.is_empty() {
            self.close_checkout(cx);
            return;
        }
        if let Some(checkout) = &self.checkout {
            checkout
                .review
                .update(cx, |review, cx| review.set_roots(roots, window, cx));
        }
    }

    /// The review page over the whole of Discover, while it is open or closing.
    pub(super) fn render_checkout(
        &self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Option<AnyElement> {
        let checkout = self.checkout.as_ref()?;
        let Some(progress) =
            motion::surface_progress("content-cart-checkout", !checkout.closing, window, cx)
        else {
            cx.defer_in(window, |view, _, cx| view.drop_closed_checkout(cx));
            return None;
        };
        // Keep the review hidden while its container is still narrow.
        const REVEAL_AT: f32 = 0.8;
        let content = (!checkout.closing).then(|| {
            let review = div()
                .opacity(((progress - REVEAL_AT) / (1. - REVEAL_AT)).clamp(0., 1.))
                .child(checkout.review.clone());
            page_scroll("content-cart-checkout-scroll", review).without_scrollbar()
        });
        let surface = div()
            .id("content-cart-checkout")
            .absolute()
            .inset_0()
            .occlude()
            .overflow_hidden()
            .children(content);
        Some(expand_from_capsule(surface, progress, cx).into_any_element())
    }
}
