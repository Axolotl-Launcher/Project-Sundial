// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Short transitions for content and floating surfaces. GPUI renders every
//! animation in its settled state when the platform asks for reduced motion.

use std::{cell::Cell, rc::Rc, time::Duration};

use crate::tokens::DECELERATE_MIN;
use gpui_kit::base::{Easing, LogicalStyledExt, Presence, Transition, transition};

use crate::{
    ActiveTheme, Animation, AnimationElement, AnimationExt, AnyElement, App, Bounds, Div,
    ElementId, Hsla, IntoElement, ParentElement, Pixels, RenderOnce, Styled, Window, canvas, div,
    fill, px,
};

/// How long a floating surface takes to arrive.
pub const ENTER_DURATION: Duration = Duration::from_millis(240);
/// How long a floating surface takes to leave; shorter so dismissal feels immediate.
pub const EXIT_DURATION: Duration = Duration::from_millis(160);
/// How long swapped content takes to settle, such as a new preview or layout.
pub const SWAP_DURATION: Duration = Duration::from_millis(180);

fn ease_out(delta: f32) -> f32 {
    1. - (1. - delta).powi(4)
}

fn ease_in(delta: f32) -> f32 {
    delta * delta * delta
}

fn arrival(duration: Duration) -> Animation {
    Animation::new(duration).with_easing(ease_out)
}

// Fluent UI curveEasyEase, curveDecelerateMid and curveDecelerateMin.
// Reveal the incoming content early so its travel is visible.
const EASY_EASE: Easing = Easing::CubicBezier {
    x1: 0.33,
    y1: 0.,
    x2: 0.67,
    y2: 1.,
};
const DECELERATE_MID: Easing = Easing::CubicBezier {
    x1: 0.,
    y1: 0.,
    x2: 0.,
    y2: 1.,
};
// WinUI SlideNavigationTransitionInfo uses different splines on either
// side of the swap. The incoming page covers most of its travel early.
const SLIDE_IN: Easing = Easing::CubicBezier {
    x1: 0.1,
    y1: 0.9,
    x2: 0.2,
    y2: 1.,
};
const SLIDE_OUT: Easing = Easing::CubicBezier {
    x1: 0.7,
    y1: 0.,
    x2: 1.,
    y2: 0.5,
};
const PAGE_EXIT: Duration = Duration::from_millis(70);
const PAGE_FADE: Duration = Duration::from_millis(100);
const PAGE_SLIDE: Duration = Duration::from_millis(200);
const HORIZONTAL_EXIT: Duration = Duration::from_millis(100);
const HORIZONTAL_SLIDE: Duration = Duration::from_millis(280);
const PAGE_RISE: Pixels = px(28.);
const PAGE_TRAVEL: Pixels = px(200.);
const RETURN_TRAVEL: Pixels = px(150.);
const SECTION_TRAVEL: Pixels = px(80.);
const PANE_TRAVEL: Pixels = px(16.);
const PREVIEW_TRAVEL: Pixels = px(56.);

/// Direction of an incoming page relative to the reading order.
#[derive(Clone, Copy, Default)]
pub enum PageSlide {
    #[default]
    Still,
    Up,
    Forward,
    Back,
}

impl PageSlide {
    /// The key follows the displayed destination across redraws.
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
            .transition(Transition::new(PAGE_FADE).easing(DECELERATE_MID))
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

/// Move the old page opposite to the incoming one. The caller owns the swap.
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

/// Crossfade only when a mounted skeleton is replaced by its content.
pub fn loading_swap(
    id: impl Into<ElementId>,
    content: Option<AnyElement>,
    window: &mut Window,
    cx: &mut App,
    placeholder: impl FnOnce(&App) -> AnyElement,
) -> AnyElement {
    let ready = content.is_some();
    let duration = if ready { SWAP_DURATION } else { Duration::ZERO };
    let opacity = transition(
        id.into(),
        if ready { 1_f32 } else { 0. },
        Transition::new(duration).easing(EASY_EASE),
        window,
        cx,
    );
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

/// Slide changed sections in their navigation order, skipping the initial mount.
pub fn slide_section(element: Div, id: &'static str, index: usize) -> impl IntoElement {
    SlidingSection {
        element,
        id,
        index,
        travel: SECTION_TRAVEL,
    }
}

/// Slide a full-size child page in from the end, or its parent from the start.
pub fn drill_in(element: Div, id: &'static str, detail: bool) -> impl IntoElement {
    SlidingSection {
        element,
        id,
        index: usize::from(detail),
        travel: PAGE_TRAVEL,
    }
}

/// Keep controls within the narrow margins of a dialog or inspector.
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

fn ordered_slide(id: &'static str, index: usize, window: &mut Window, cx: &mut App) -> PageSlide {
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

/// The next preview rises from below and the previous one settles from above.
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
        .transition(Transition::new(PAGE_FADE).easing(DECELERATE_MID))
        .sample(window, cx)
        .progress;
    element
        .relative()
        .top(distance * (1. - position))
        .opacity(opacity)
}

pub(crate) type SelectionBounds = Rc<Cell<Option<Bounds<Pixels>>>>;

/// Follow a measured selection in local coordinates, even while the page moves.
pub(crate) fn selection_indicator(
    selected: SelectionBounds,
    radius: Pixels,
    inset: Pixels,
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
            let mut quad = fill(visible, cx.theme().button_secondary_hover).corner_radii(radius);
            if let Some(color) = border {
                quad = quad.border_widths(px(1.)).border_color(color);
            }
            window.paint_quad(quad);
        },
    )
    .absolute()
    .inset_0()
}

/// Samples a reversible surface transition. Drop the surface when its exit finishes.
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

/// Fades content in when it first renders under `id`.
pub fn fade_in<E>(element: E, id: impl Into<ElementId>) -> AnimationElement<E>
where
    E: Styled + IntoElement + 'static,
{
    element.with_animation(id, arrival(SWAP_DURATION), |element, delta| {
        element.opacity(delta)
    })
}

/// Slides an end-anchored surface in from beyond its resting `inset`.
pub fn slide_in_from_end<E>(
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
            .right(inset - travel * (1. - delta))
            .opacity(delta.clamp(0., 1.))
    })
}

/// Slides an end-anchored surface back out past its resting `inset`.
pub fn slide_out_to_end<E>(
    element: E,
    id: impl Into<ElementId>,
    inset: Pixels,
    travel: Pixels,
) -> AnimationElement<E>
where
    E: Styled + IntoElement + 'static,
{
    let exit = Animation::new(EXIT_DURATION).with_easing(ease_in);
    element.with_animation(id, exit, move |element, delta| {
        element.right(inset - travel * delta).opacity(1. - delta)
    })
}

/// Raises a bottom-anchored surface from below its resting `inset`.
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

/// Lowers a top-anchored panel into place, for popups that open downward.
pub fn drop_in<E>(element: E, id: impl Into<ElementId>, travel: Pixels) -> AnimationElement<E>
where
    E: Styled + IntoElement + 'static,
{
    element.with_animation(id, arrival(SWAP_DURATION), move |element, delta| {
        element.mt(-travel * (1. - delta)).opacity(delta)
    })
}

/// Raises a panel above a bottom trigger without resizing its siblings.
pub fn unfold_above<E>(element: E, id: impl Into<ElementId>, travel: Pixels) -> AnimationElement<E>
where
    E: Styled + IntoElement + 'static,
{
    element.with_animation(id, arrival(SWAP_DURATION), move |element, delta| {
        element.relative().top(travel * (1. - delta)).opacity(delta)
    })
}

/// Inset fractions of the collapsed capsule within the page it expands over.
const CAPSULE_SIDE: f32 = 0.3;
const CAPSULE_TOP: f32 = 0.88;

/// Grows a page-filling surface out of the selection capsule.
pub fn expand_from_capsule<E: Styled>(element: E, progress: f32, cx: &App) -> E {
    let rest = 1. - progress;
    let capsule = crate::rgb(crate::Palette::current(cx).colors().floating_toolbar);
    element
        .top(crate::relative(CAPSULE_TOP * rest))
        .left(crate::relative(CAPSULE_SIDE * rest))
        .right(crate::relative(CAPSULE_SIDE * rest))
        .bottom(crate::discover_capsule::CAPSULE_BOTTOM * rest)
        .rounded(crate::discover_capsule::CAPSULE_HEIGHT / 2. * rest)
        .bg(cx
            .theme()
            .background
            .blend(crate::Hsla::from(capsule).opacity(rest)))
}

#[cfg(all(test, feature = "test-support"))]
#[path = "../../../tests/frontend/ui/src/motion.rs"]
mod tests;
