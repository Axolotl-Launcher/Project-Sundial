// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

pub use crate::motion_tokens::{
    DECELERATE_MID, DECELERATE_MIN, EASE_MOVE, EASY_EASE, HORIZONTAL_SLIDE, HOVER_DURATION,
    PAGE_SLIDE, SLIDE_IN, SLIDE_OUT,
};

use std::{cell::Cell, rc::Rc, time::Duration};

use gpui_kit::base::{LogicalStyledExt, Presence, Transition, transition};

use crate::{
    ActiveTheme, Animation, AnimationElement, AnimationExt, AnyElement, App, Bounds, Div,
    ElementId, Hsla, IntoElement, ParentElement, Pixels, RenderOnce, Styled, Window, canvas, div,
    fill, px,
};

pub const ENTER_DURATION: Duration = Duration::from_millis(240);
pub const EXIT_DURATION: Duration = Duration::from_millis(160);
pub const SWAP_DURATION: Duration = Duration::from_millis(180);
pub const FADE_DURATION: Duration = Duration::from_millis(100);

fn ease_out(delta: f32) -> f32 {
    1. - (1. - delta).powi(4)
}

fn arrival(duration: Duration) -> Animation {
    Animation::new(duration).with_easing(ease_out)
}

pub const PAGE_EXIT: Duration = Duration::from_millis(70);
pub const HORIZONTAL_EXIT: Duration = Duration::from_millis(100);
const PAGE_RISE: Pixels = px(28.);
const PAGE_TRAVEL: Pixels = px(200.);
const RETURN_TRAVEL: Pixels = px(150.);
const SECTION_TRAVEL: Pixels = px(80.);
const PANE_TRAVEL: Pixels = px(16.);
const PREVIEW_TRAVEL: Pixels = px(56.);

#[derive(Clone, Copy, Default)]
pub enum PageSlide {
    #[default]
    Still,
    Up,
    Forward,
    Back,
}

impl PageSlide {
    pub fn enter<E: Styled>(
        self,
        element: E,
        id: impl Into<ElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> E {
        self.slide(element, id.into(), PAGE_TRAVEL, window, cx)
    }

    fn slide<E: Styled>(
        self,
        element: E,
        id: ElementId,
        travel: Pixels,
        window: &mut Window,
        cx: &mut App,
    ) -> E {
        if matches!(self, Self::Still) {
            return element;
        }
        let vertical = matches!(self, Self::Up);
        let movement = if vertical {
            Transition::new(PAGE_SLIDE).easing(DECELERATE_MIN)
        } else {
            Transition::new(HORIZONTAL_SLIDE).easing(SLIDE_IN)
        };
        let opacity = Presence::new((id.clone(), "fade"), true)
            .transition(Transition::new(FADE_DURATION).easing(DECELERATE_MID))
            .sample(window, cx)
            .progress;
        let position = Presence::new((id, "slide"), true)
            .transition(movement)
            .sample(window, cx)
            .progress;
        let remaining = 1. - position;
        let page = element.relative().opacity(if vertical {
            opacity
        } else {
            0.6 + 0.4 * opacity
        });
        match self {
            Self::Up => page.top(PAGE_RISE * remaining),
            Self::Forward => page.inset_s(travel * remaining, cx),
            Self::Back => page.inset_s(-travel.min(RETURN_TRAVEL) * remaining, cx),
            Self::Still => page,
        }
    }
}

pub fn exit_page(
    element: Div,
    id: impl Into<ElementId>,
    destination: Option<PageSlide>,
    window: &mut Window,
    cx: &mut App,
) -> (Div, bool) {
    let (distance, transition_out) = match destination {
        Some(PageSlide::Forward) => (
            -RETURN_TRAVEL,
            Transition::new(HORIZONTAL_EXIT).easing(SLIDE_OUT),
        ),
        Some(PageSlide::Back) => (
            PAGE_TRAVEL,
            Transition::new(HORIZONTAL_EXIT).easing(SLIDE_OUT),
        ),
        _ => (Pixels::ZERO, Transition::new(PAGE_EXIT).easing(EASY_EASE)),
    };
    let leaving = destination.is_some();
    let progress = transition(
        (id.into(), "exit"),
        if leaving { 1_f32 } else { 0. },
        transition_out,
        window,
        cx,
    );
    let exiting = element
        .relative()
        .inset_s(distance * progress, cx)
        .opacity(1. - progress);
    (exiting, leaving && progress >= 1.)
}

pub fn swap_progress(
    id: impl Into<ElementId>,
    active: bool,
    window: &mut Window,
    cx: &mut App,
) -> f32 {
    let duration = if crate::mode::reduced_motion(cx) {
        Duration::ZERO
    } else {
        SWAP_DURATION
    };
    transition(
        id.into(),
        f32::from(active),
        Transition::new(duration).easing(DECELERATE_MIN),
        window,
        cx,
    )
}

pub fn image_reveal(
    id: impl Into<ElementId>,
    ready: bool,
    window: &mut Window,
    cx: &mut App,
) -> f32 {
    if crate::mode::reduced_motion(cx) {
        return f32::from(ready);
    }
    let duration = if ready { SWAP_DURATION } else { Duration::ZERO };
    transition(
        id.into(),
        f32::from(ready),
        Transition::new(duration).easing(EASY_EASE),
        window,
        cx,
    )
}

pub fn loading_swap(
    id: impl Into<ElementId>,
    content: Option<AnyElement>,
    window: &mut Window,
    cx: &mut App,
    placeholder: impl FnOnce(&App) -> AnyElement,
) -> AnyElement {
    let opacity = image_reveal(id, content.is_some(), window, cx);
    let Some(content) = content else {
        return placeholder(cx);
    };
    if opacity >= 1. {
        return content;
    }
    div()
        .relative()
        .w_full()
        .child(
            div()
                .absolute()
                .inset_0()
                .overflow_hidden()
                .opacity(1. - opacity)
                .child(placeholder(cx)),
        )
        .child(div().w_full().opacity(opacity).child(content))
        .into_any_element()
}

pub fn slide_section(element: Div, id: &'static str, index: usize) -> impl IntoElement {
    SlidingSection {
        element,
        id,
        index,
        travel: SECTION_TRAVEL,
    }
}

pub fn drill_in(element: Div, id: &'static str, detail: bool) -> impl IntoElement {
    SlidingSection {
        element,
        id,
        index: usize::from(detail),
        travel: PAGE_TRAVEL,
    }
}

pub fn slide_pane(element: Div, id: &'static str, index: usize) -> impl IntoElement {
    SlidingSection {
        element,
        id,
        index,
        travel: PANE_TRAVEL,
    }
}

#[derive(IntoElement)]
struct SlidingSection {
    element: Div,
    id: &'static str,
    index: usize,
    travel: Pixels,
}

impl RenderOnce for SlidingSection {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self {
            element,
            id,
            index,
            travel,
        } = self;
        let slide = ordered_slide(id, index, window, cx);
        slide.slide(element, (id, index).into(), travel, window, cx)
    }
}

pub(crate) fn ordered_slide(
    id: &'static str,
    index: usize,
    window: &mut Window,
    cx: &mut App,
) -> PageSlide {
    let state = window.use_keyed_state(id, cx, |_, _| (index, PageSlide::Still));
    let (previous, current) = *state.read(cx);
    let slide = match index.cmp(&previous) {
        std::cmp::Ordering::Greater => PageSlide::Forward,
        std::cmp::Ordering::Less => PageSlide::Back,
        std::cmp::Ordering::Equal => return current,
    };
    state.update(cx, |state, _| *state = (index, slide));
    slide
}

pub fn slide_preview(element: Div, index: usize, window: &mut Window, cx: &mut App) -> Div {
    let id = "drawer-preview";
    let distance = match ordered_slide(id, index, window, cx) {
        PageSlide::Forward => PREVIEW_TRAVEL,
        PageSlide::Back => -PREVIEW_TRAVEL,
        _ => return element,
    };
    let key = ElementId::named_usize(id, index);
    let position = Presence::new((key.clone(), "slide"), true)
        .transition(Transition::new(ENTER_DURATION).easing(DECELERATE_MIN))
        .sample(window, cx)
        .progress;
    let opacity = Presence::new((key, "fade"), true)
        .transition(Transition::new(FADE_DURATION).easing(DECELERATE_MID))
        .sample(window, cx)
        .progress;
    element
        .relative()
        .top(distance * (1. - position))
        .opacity(opacity)
}

pub(crate) type SelectionBounds = Rc<Cell<Option<Bounds<Pixels>>>>;

pub(crate) fn selection_indicator(
    selected: SelectionBounds,
    radius: Pixels,
    inset: Pixels,
    opacity: f32,
    border: Option<Hsla>,
) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |track, _, window, cx| {
            let Some(mut target) = selected.get() else {
                return;
            };
            target.origin -= track.origin;
            let slide = Transition::new(SWAP_DURATION).easing(DECELERATE_MIN);
            let mut bounds = transition("selection-indicator", target, slide, window, cx);
            bounds.origin += track.origin;
            let visible = bounds.intersect(&track.dilate(-inset));
            let mut quad = fill(
                visible,
                crate::SurfaceLevels::current(cx).raised.opacity(opacity),
            )
            .corner_radii(radius);
            if let Some(color) = border {
                quad = quad.border_widths(px(1.)).border_color(color);
            }
            window.paint_quad(quad);
        },
    )
    .absolute()
    .inset_0()
}

pub fn surface_progress(
    id: &'static str,
    open: bool,
    window: &mut Window,
    cx: &mut App,
) -> Option<f32> {
    let duration = if open { ENTER_DURATION } else { EXIT_DURATION };
    let easing = cx.theme().motion_tokens().easing_move.clone();
    let sample = Presence::new(id, open)
        .transition(Transition::new(duration).easing(easing))
        .sample(window, cx);
    (open || sample.progress > 0.).then_some(sample.progress)
}

pub fn rise_in<E>(
    element: E,
    id: impl Into<ElementId>,
    inset: Pixels,
    travel: Pixels,
) -> AnimationElement<E>
where
    E: Styled + IntoElement + 'static,
{
    element.with_animation(id, arrival(ENTER_DURATION), move |element, delta| {
        element
            .bottom(inset - travel * (1. - delta))
            .opacity(delta.clamp(0., 1.))
    })
}

pub fn unfold_above<E>(element: E, id: impl Into<ElementId>, travel: Pixels) -> AnimationElement<E>
where
    E: Styled + IntoElement + 'static,
{
    element.with_animation(id, arrival(SWAP_DURATION), move |element, delta| {
        element.relative().top(travel * (1. - delta)).opacity(delta)
    })
}

#[cfg(all(test, feature = "test-support"))]
#[path = "../../../tests/frontend/ui/src/motion.rs"]
mod tests;
