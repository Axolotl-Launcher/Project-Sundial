// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Transfer the open caption between cards while each thumbnail keeps its own zoom.
use axlauncher_ui::{
    ActiveTheme, App, Entity, Pixels, Point, WeakEntity, Window, WindowExt,
    kit::base::{MotionStatus, ReducedMotion, Transition, TransitionState, transition},
    motion,
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::{Duration, Instant},
};

const HOVER_DELAY: Duration = Duration::from_millis(500);
const GAP_GRACE: Duration = Duration::from_millis(100);

// A virtualized card can disappear without a pointer exit.
#[derive(Clone, Default)]
pub(super) struct HoverPreview(Rc<RefCell<Option<Preview>>>);

struct Preview {
    card: WeakEntity<Hover>,
    expires: Option<Instant>,
}

impl Preview {
    fn expired(&self, cx: &App) -> bool {
        self.expires
            .is_some_and(|end| cx.background_executor().now() >= end)
    }
}

pub(super) struct Sample {
    pub(super) visible: f32,
    pub(super) amount: f32,
    pub(super) zoom: f32,
    pub(super) slide: Slide,
}

impl HoverPreview {
    pub(super) fn sample(&self, card: &Entity<Hover>, window: &mut Window, cx: &mut App) -> Sample {
        let hover = card.read(cx).clone();
        let held = self.holds(card, window, cx);
        let over = hover.over || held;
        let visible = hover.visibility(over, window, cx);
        let (amount, zoom) = hover.expansion(over, held, window, cx);
        if over && !held && amount > 0. {
            self.show(card);
        }
        Sample {
            visible,
            amount,
            zoom,
            slide: hover.slide,
        }
    }

    fn show(&self, card: &Entity<Hover>) {
        self.0.replace(Some(Preview {
            card: card.downgrade(),
            expires: None,
        }));
    }

    pub(super) fn change(&self, card: &Entity<Hover>, over: bool, inside: bool, cx: &mut App) {
        let previous = if over {
            self.transfer(card, cx)
        } else {
            self.leave(card, inside, cx);
            None
        };
        card.update(cx, |hover, cx| {
            hover.change(over, previous);
            cx.notify();
        });
    }

    fn transfer(&self, card: &Entity<Hover>, cx: &mut App) -> Option<Hover> {
        let mut active = self.0.borrow_mut();
        let preview = active.as_mut().filter(|p| !p.expired(cx))?;
        let previous = preview.card.upgrade()?;
        preview.expires = None;
        if previous == *card {
            return None;
        }
        preview.card = card.downgrade();
        Some(previous.update(cx, |state, cx| {
            cx.notify();
            std::mem::take(state)
        }))
    }

    fn leave(&self, card: &Entity<Hover>, inside: bool, cx: &App) {
        let mut active = self.0.borrow_mut();
        let Some(preview) = active.as_mut().filter(|p| p.card == *card) else {
            return;
        };
        if inside {
            preview.expires = Some(cx.background_executor().now() + GAP_GRACE);
        } else {
            *active = None;
        }
    }

    fn holds(&self, card: &Entity<Hover>, window: &mut Window, cx: &App) -> bool {
        let preview = self.0.borrow();
        let Some(preview) = preview.as_ref() else {
            return false;
        };
        if preview.card != *card || preview.expired(cx) {
            return false;
        }
        if preview.expires.is_some() {
            window.request_animation_frame();
        }
        true
    }
}

#[derive(Clone, Default)]
pub(super) struct Hover {
    over: bool,
    caption: TransitionState<f32>,
    growth: TransitionState<f32>,
    slide: Slide,
}

#[derive(Clone, Default)]
pub(super) struct Slide {
    origin: TransitionState<Point<Pixels>>,
    moving: Rc<Cell<bool>>,
}

impl Slide {
    fn start(&self) {
        self.moving.set(true);
    }

    pub(super) fn position(
        &self,
        target: Point<Pixels>,
        window: &mut Window,
        cx: &mut App,
    ) -> Point<Pixels> {
        let duration = if self.moving.get() {
            motion::SWAP_DURATION
        } else {
            Duration::ZERO
        };
        let sample = self
            .origin
            .sample(target, Transition::new(duration), window, cx);
        self.moving.set(sample.status == MotionStatus::Running);
        sample.value
    }
}

impl Hover {
    fn change(&mut self, over: bool, previous: Option<Self>) {
        if let Some(previous) = previous {
            // Reuse the live transitions so a reversal starts at the current position.
            *self = previous;
            self.slide.start();
        }
        self.over = over;
    }

    fn visibility(&self, over: bool, window: &mut Window, cx: &mut App) -> f32 {
        let duration = if over {
            motion::ENTER_DURATION
        } else {
            motion::EXIT_DURATION
        };
        let timing =
            Transition::new(duration).easing(cx.theme().motion_tokens().easing_move.clone());
        self.caption
            .sample(f32::from(over), timing, window, cx)
            .value
    }

    fn expansion(&self, over: bool, held: bool, window: &mut Window, cx: &mut App) -> (f32, f32) {
        let timing = if over {
            Transition::new(motion::ENTER_DURATION)
                .delay(HOVER_DELAY)
                .reduced_motion(ReducedMotion::Continue)
        } else {
            Transition::new(motion::EXIT_DURATION)
        };
        let target = f32::from(over);
        let amount = self.growth.sample(target, timing.clone(), window, cx).value;
        // Image zoom stays keyed to each cell even as the caption changes hands.
        let timing = if held {
            Transition::new(motion::SWAP_DURATION)
        } else {
            timing
        };
        let zoom = transition("thumbnail-growth", target, timing, window, cx);
        if (amount > 0. || zoom > 0.) && window.has_active_dialog(cx) {
            return (0., 0.);
        }
        if cx.reduce_motion() {
            return (f32::from(amount > 0.), 0.);
        }
        (amount, zoom)
    }
}
