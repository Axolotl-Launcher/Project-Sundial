// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! A zoomable image surface for document dialogs and embedded previews.

mod toolbar;

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use axlauncher_ui::kit::Size;
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, App, AvailableSpace, Bounds, ClickEvent, Context, CursorStyle, DialogEntrance,
    DragMoveEvent, FocusHandle, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent, PinchEvent,
    Pixels, Point, Render, RenderImage, Role, ScrollEvent, SharedString, Window, WindowExt, canvas,
    div, img, point,
};

const MIN_ZOOM: f32 = 0.25;
const MAX_ZOOM: f32 = 8.;
const BUTTON_ZOOM_STEP: f32 = 1.25;
const WHEEL_ZOOM_STEP: f32 = 1.15;
const KEYBOARD_PAN_STEP_REMS: f32 = 2.;
const OPENING_HORIZONTAL_INSET_REMS: f32 = 4.;
const OPENING_VERTICAL_INSET_REMS: f32 = 8.;

pub(super) fn open(image: Arc<RenderImage>, name: SharedString, window: &mut Window, cx: &mut App) {
    let viewer = cx.new(|cx| ImageViewer::new(image, name, cx));
    let focus = viewer.read(cx).focus.clone();
    window.open_dialog(cx, move |dialog, window, cx| {
        let viewport = window.viewport_size();
        let viewer = viewer.clone();
        dialog
            .centered()
            .entrance(DialogEntrance::FadeSlide)
            .close_button(false)
            .min_h_0()
            .p_0()
            .border_0()
            .shadow_none()
            .bg(cx.theme().background.opacity(0.))
            .w(viewport.width)
            .h(viewport.height)
            .content(move |content, _, _| content.p_0().min_h_0().child(viewer.clone()))
    });
    focus.focus(window, cx);
}

/// Zoom commands for a host toolbar or keyboard shortcut.
#[derive(Clone, Copy)]
pub enum ZoomAction {
    In,
    Out,
    Fit,
}

/// A preview owns the transform for a single image.
pub struct ImageViewer {
    image: Arc<RenderImage>,
    embedded: bool,
    name: SharedString,
    intrinsic: Size<Pixels>,
    layout: Rc<Cell<ImageLayout>>,
    transform: ViewTransform,
    drag_origin: Option<(Point<Pixels>, Point<Pixels>)>,
    focus: FocusHandle,
}

impl ImageViewer {
    fn new(image: Arc<RenderImage>, name: SharedString, cx: &mut Context<'_, Self>) -> Self {
        Self::from_image(image, name, false, cx)
    }

    /// Fit a host-owned preview to the frame and release its atlas entry on dismissal.
    pub fn embedded(
        image: Arc<RenderImage>,
        name: SharedString,
        cx: &mut Context<'_, Self>,
    ) -> Self {
        cx.on_release(|view, cx| axlauncher_ui::defer_drop_image(view.image.clone(), cx))
            .detach();
        Self::from_image(image, name, true, cx)
    }

    fn from_image(
        image: Arc<RenderImage>,
        name: SharedString,
        embedded: bool,
        cx: &mut Context<'_, Self>,
    ) -> Self {
        let intrinsic = image
            .size(0)
            .map(|pixels| Pixels::from(i32::from(pixels) as f32));
        Self {
            image,
            embedded,
            name: name.trim().to_owned().into(),
            intrinsic,
            layout: Rc::default(),
            transform: if embedded {
                ViewTransform::fitted()
            } else {
                ViewTransform::default()
            },
            drag_origin: None,
            focus: cx.focus_handle().tab_stop(!embedded),
        }
    }

    fn zoom_at(&mut self, factor: f32, anchor: Point<Pixels>, cx: &mut Context<'_, Self>) {
        self.transform.zoom_at(factor, anchor, self.layout.get());
        cx.notify();
    }

    pub fn zoom(&mut self, action: ZoomAction, cx: &mut Context<'_, Self>) {
        let factor = match action {
            ZoomAction::In => BUTTON_ZOOM_STEP,
            ZoomAction::Out => 1. / BUTTON_ZOOM_STEP,
            ZoomAction::Fit => {
                self.transform = ViewTransform::fitted();
                self.drag_origin = None;
                cx.notify();
                return;
            }
        };
        self.zoom_at(factor, self.layout.get().stage.center(), cx);
    }

    fn start_pan(&mut self, event: &MouseDownEvent, _: &mut Window, _: &mut Context<'_, Self>) {
        let layout = self.layout.get();
        let bounds = self.transform.bounds(layout);
        self.drag_origin = (self.transform.can_pan() && bounds.contains(&event.position))
            .then_some((event.position, bounds.center() - layout.stage.center()));
    }

    fn pan(&mut self, event: &DragMoveEvent<PanImage>, _: &mut Window, cx: &mut Context<'_, Self>) {
        if let Some((pointer, offset)) = self.drag_origin {
            self.transform
                .pan_to(offset + event.event.position - pointer, self.layout.get());
            cx.notify();
        }
    }

    fn pan_with_keyboard(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if !self.transform.can_pan() || event.keystroke.modifiers.modified() {
            return;
        }
        let step = window.rem_size() * KEYBOARD_PAN_STEP_REMS;
        let delta = match event.keystroke.key.as_str() {
            "left" => point(step, Pixels::ZERO),
            "right" => point(-step, Pixels::ZERO),
            "up" => point(Pixels::ZERO, step),
            "down" => point(Pixels::ZERO, -step),
            _ => return,
        };
        let layout = self.layout.get();
        let offset = self.transform.bounds(layout).center() - layout.stage.center();
        self.transform.pan_to(offset + delta, layout);
        if self.transform.offset != offset {
            cx.notify();
        }
        cx.stop_propagation();
    }

    fn click(&mut self, event: &ClickEvent, window: &mut Window, cx: &mut Context<'_, Self>) {
        let bounds = self.transform.bounds(self.layout.get());
        if event
            .mouse_position()
            .is_some_and(|position| !bounds.contains(&position))
        {
            window.close_dialog(cx);
        }
    }

    fn image_canvas(&self) -> impl IntoElement + use<> {
        let layout = self.layout.clone();
        let transform = self.transform;
        let intrinsic = self.intrinsic;
        let image = self.image.clone();
        canvas(
            move |bounds, window, cx| {
                let image_layout =
                    ImageLayout::new(intrinsic, bounds, window.viewport_size(), window.rem_size());
                layout.set(image_layout);
                let bounds = transform.bounds(image_layout);
                let mut image = img(image)
                    .id("preview-image")
                    .debug_selector(|| "preview-image".into())
                    .w(bounds.size.width)
                    .h(bounds.size.height)
                    .into_any_element();
                image.prepaint_as_root(
                    bounds.origin,
                    bounds.size.map(AvailableSpace::Definite),
                    window,
                    cx,
                );
                image
            },
            |_, mut image, window, cx| image.paint(window, cx),
        )
        .size_full()
    }

    fn stage(&self, cx: &mut Context<'_, Self>) -> impl IntoElement + use<> {
        let ring = cx.theme().ring;
        div()
            .id(if self.embedded {
                "embedded-image-preview"
            } else {
                "markdown-image-preview"
            })
            .absolute()
            .inset_0()
            .track_focus(&self.focus)
            .border_1()
            .border_color(ring.opacity(0.))
            .focus_visible(move |style| style.border_color(ring))
            .role(Role::Image)
            .aria_label(if self.name.is_empty() {
                SharedString::from("Image preview")
            } else {
                self.name.clone()
            })
            .when(!self.embedded, |stage| {
                stage
                    .aria_description("Use the arrow keys to pan the zoomed image")
                    .on_click(cx.listener(Self::click))
            })
            .when(self.transform.can_pan(), |stage| {
                stage.cursor(CursorStyle::OpenHand)
            })
            .on_scroll(cx.listener(|view, event: &ScrollEvent, window, cx| {
                let delta = event.delta.pixel_delta(window.rem_size()).y / window.rem_size();
                view.zoom_at(WHEEL_ZOOM_STEP.powf(delta), event.position, cx);
                cx.stop_propagation();
            }))
            .on_pinch(cx.listener(|view, event: &PinchEvent, _, cx| {
                view.zoom_at(1. + event.delta, event.position, cx);
                cx.stop_propagation();
            }))
            .when(self.transform.can_pan(), |stage| {
                stage
                    .on_mouse_down(MouseButton::Left, cx.listener(Self::start_pan))
                    .on_drag(PanImage, |_, _, _, cx| cx.new(|_| PanImage))
                    .on_drag_move(cx.listener(Self::pan))
            })
            .child(self.image_canvas())
    }
}

impl Render for ImageViewer {
    fn render(&mut self, _: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        div()
            .id("image-preview")
            .relative()
            .size_full()
            .overflow_hidden()
            .child(self.stage(cx))
            .when(!self.embedded, |view| {
                view.on_key_down(cx.listener(Self::pan_with_keyboard))
                    .when(!self.name.is_empty(), |view| view.child(self.caption(cx)))
                    .child(self.toolbar(cx))
            })
    }
}

struct PanImage;

impl Render for PanImage {
    fn render(&mut self, _: &mut Window, _: &mut Context<'_, Self>) -> impl IntoElement {
        div().size_0()
    }
}

#[derive(Clone, Copy, Default)]
struct ViewTransform {
    zoom: Option<f32>,
    offset: Point<Pixels>,
}

impl ViewTransform {
    fn fitted() -> Self {
        Self {
            zoom: Some(1.),
            offset: Point::default(),
        }
    }

    fn level(self, layout: ImageLayout) -> f32 {
        self.zoom.unwrap_or_else(|| layout.opening_zoom())
    }

    fn can_pan(self) -> bool {
        self.zoom.is_some_and(|zoom| zoom > 1.)
    }

    fn zoom_at(&mut self, factor: f32, anchor: Point<Pixels>, layout: ImageLayout) {
        let current_zoom = self.level(layout);
        let zoom = (current_zoom * factor).clamp(layout.minimum_zoom(), MAX_ZOOM);
        let image_center = self.bounds(layout).center();
        let offset =
            anchor + (image_center - anchor) * (zoom / current_zoom) - layout.stage.center();
        self.zoom = Some(zoom);
        self.pan_to(offset, layout);
    }

    fn pan_to(&mut self, offset: Point<Pixels>, layout: ImageLayout) {
        self.offset = clamp_offset(offset, self.image_size(layout), layout.stage.size);
    }

    fn image_size(self, layout: ImageLayout) -> Size<Pixels> {
        if let Some(zoom) = self.zoom {
            return layout.fitted.map(|side| side * zoom);
        }
        layout.opening
    }

    fn bounds(self, layout: ImageLayout) -> Bounds<Pixels> {
        let image = self.image_size(layout);
        let offset = clamp_offset(self.offset, image, layout.stage.size);
        Bounds::centered_at(layout.stage.center() + offset, image)
    }
}

#[derive(Clone, Copy, Default)]
struct ImageLayout {
    stage: Bounds<Pixels>,
    fitted: Size<Pixels>,
    opening: Size<Pixels>,
}

impl ImageLayout {
    fn new(
        intrinsic: Size<Pixels>,
        stage: Bounds<Pixels>,
        viewport: Size<Pixels>,
        rem: Pixels,
    ) -> Self {
        let opening_area = Size {
            width: (viewport.width - rem * OPENING_HORIZONTAL_INSET_REMS).min(stage.size.width),
            height: (viewport.height - rem * OPENING_VERTICAL_INSET_REMS).min(stage.size.height),
        };
        let opening_limit = Size {
            width: opening_area.width.min(intrinsic.width),
            height: opening_area.height.min(intrinsic.height),
        };
        Self {
            stage,
            opening: fit_image(intrinsic, opening_limit),
            fitted: fit_image(intrinsic, stage.size),
        }
    }

    fn opening_zoom(self) -> f32 {
        if self.opening.width > Pixels::ZERO && self.fitted.width > Pixels::ZERO {
            return self.opening.width / self.fitted.width;
        }
        1.
    }

    fn minimum_zoom(self) -> f32 {
        MIN_ZOOM * self.opening_zoom().min(1.)
    }
}

fn clamp_offset(
    offset: Point<Pixels>,
    image: Size<Pixels>,
    viewport: Size<Pixels>,
) -> Point<Pixels> {
    let overflow = (image - viewport).map(|side| side.max(Pixels::ZERO) / 2.);
    point(
        offset.x.clamp(-overflow.width, overflow.width),
        offset.y.clamp(-overflow.height, overflow.height),
    )
}

fn fit_image(intrinsic: Size<Pixels>, available: Size<Pixels>) -> Size<Pixels> {
    let scale = (available.width / intrinsic.width)
        .min(available.height / intrinsic.height)
        .max(0.);
    intrinsic.map(|side| side * scale)
}

#[cfg(test)]
#[path = "../../../tests/frontend/content-render/src/image_preview.rs"]
mod tests;
