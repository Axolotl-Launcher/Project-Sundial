// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Short entrance and exit motions for floating surfaces. GPUI renders every
//! animation in its settled state when the platform asks for reduced motion.

use std::time::Duration;

use crate::{Animation, AnimationElement, AnimationExt, ElementId, IntoElement, Pixels, Styled};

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

/// Inset fractions of the collapsed capsule within the page it expands over.
const CAPSULE_SIDE: f32 = 0.3;
const CAPSULE_TOP: f32 = 0.88;

/// Grows a page-filling surface out of the selection capsule, blending the
/// capsule's accent into the page colour, or shrinks it back when `closing`.
pub fn expand_from_capsule<E>(
    element: E,
    id: impl Into<ElementId>,
    closing: bool,
    accent: crate::Hsla,
    page: crate::Hsla,
) -> AnimationElement<E>
where
    E: Styled + IntoElement + 'static,
{
    let (duration, easing): (Duration, fn(f32) -> f32) = if closing {
        (EXIT_DURATION, ease_in)
    } else {
        (ENTER_DURATION, ease_out)
    };
    let animation = Animation::new(duration).with_easing(easing);
    element.with_animation(id, animation, move |element, delta| {
        let open = if closing { 1. - delta } else { delta }.clamp(0., 1.);
        let rest = 1. - open;
        element
            .top(crate::relative(CAPSULE_TOP * rest))
            .left(crate::relative(CAPSULE_SIDE * rest))
            .right(crate::relative(CAPSULE_SIDE * rest))
            .bottom(crate::discover_capsule::CAPSULE_BOTTOM * rest)
            .rounded(crate::discover_capsule::CAPSULE_HEIGHT / 2. * rest)
            .bg(page.blend(accent.opacity(rest)))
    })
}

/// Fades content in once its expanding surface has mostly opened.
pub fn fade_in_after_expand<E>(element: E, id: impl Into<ElementId>) -> AnimationElement<E>
where
    E: Styled + IntoElement + 'static,
{
    const START: f32 = 0.45;
    let animation = Animation::new(ENTER_DURATION)
        .with_easing(|delta| ((delta - START) / (1. - START)).clamp(0., 1.));
    element.with_animation(id, animation, |element, delta| element.opacity(delta))
}
