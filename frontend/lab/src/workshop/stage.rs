// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use axlauncher_ui::{
    ActiveTheme, AnyElement, CursorStyle, KeyDownEvent, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, Pixels, Point, ScrollEvent, canvas, div, img, prelude::*, px,
};
use camera::*;
pub(super) struct Drag {
    button: MouseButton,
    last: Point<Pixels>,
    moved: bool,
    double: bool,
}
pub(super) struct Snapshot {
    assets: Arc<Assets>,
    size: [u32; 2],
    view: axlauncher_render::structure::View,
    filter: Filters,
    selection: Arc<Selection>,
    measure: Vec<Block>,
    cached: Option<Arc<image::RgbaImage>>,
}
impl Snapshot {
    pub(super) fn capture(self, doc: &Doc) -> Result<Arc<image::RgbaImage>, String> {
        if let Some(frame) = self.cached {
            return Ok(frame);
        }
        self.draw(&mut Scene::default(), true, doc).map(Arc::new)
    }
    fn draw(
        &self,
        scene: &mut Scene,
        rebuild: bool,
        doc: &Doc,
    ) -> Result<image::RgbaImage, String> {
        let [width, height] = self.size;
        if width == 0 || height == 0 {
            return Err("No frame available".into());
        }
        if rebuild
            && let Err(error) = scene.build(
                &self.assets,
                doc,
                &self.filter,
                &self.selection,
                &self.measure,
            )
        {
            *scene = Scene::default();
            return Err(error);
        }
        let pixels = scene.draw(&self.assets, self.size, self.view);
        let mut pixels =
            image::RgbaImage::from_raw(width, height, pixels).ok_or("Invalid frame")?;
        straighten(&mut pixels);
        Ok(pixels)
    }
}
impl Workshop {
    pub(super) fn snapshot(&self) -> Option<Snapshot> {
        let [_, _, w, h] = self.stage.viewport;
        let scale = (1600. / w.max(h)).min(1.);
        let size = [(w * scale) as u32, (h * scale) as u32];
        Some(Snapshot {
            assets: self.assets.clone()?,
            size,
            view: self.editor.camera.view(size),
            filter: self.editor.filter.clone(),
            selection: self.editor.selection.clone(),
            measure: self.editor.measure.clone(),
            cached: self
                .stage
                .pixels
                .clone()
                .filter(|_| !self.stage.dirty && self.stage.scene.is_some()),
        })
    }
    pub(super) fn schedule(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if self.asset_task.is_some() {
            return;
        }
        self.step(window);
        let [_, _, w, h] = self.stage.viewport;
        if !self.stage.dirty || w < 4. || h < 4. {
            return;
        }
        let Some(doc) = self.editor.doc.clone() else {
            return;
        };
        let Some(snapshot) = self.snapshot() else {
            return;
        };
        let Some(mut scene) = self.stage.scene.take() else {
            return;
        };
        let generation = self.stage.generation.clone();
        let rebuild = self.stage.rebuild;
        self.stage.dirty = false;
        self.stage.rebuild = false;
        let job = cx.background_spawn(async move {
            let frame = snapshot.draw(&mut scene, rebuild, &doc);
            (scene, frame)
        });
        cx.spawn(async move |view, cx| {
            let (scene, frame) = job.await;
            view.update(cx, |this, cx| this.receive(&generation, scene, frame, cx))
                .unwrap_or_else(|e| tracing::debug!(%e,"Workshop closed"));
        })
        .detach();
    }
    fn present(&mut self, frame: Result<image::RgbaImage, String>, cx: &mut Context<'_, Self>) {
        let pixels = match frame {
            Ok(p) => p,
            Err(e) => {
                self.drop_frame(cx);
                self.stage.pixels = None;
                self.error = Some(e);
                return;
            }
        };
        if let Some(old) = self.stage.image.take() {
            cx.drop_image(old, None);
        }
        self.stage.pixels = Some(Arc::new(pixels.clone()));
        self.stage.image = Some(Arc::new(RenderImage::new(vec![image::Frame::new(pixels)])));
    }
    fn step(&mut self, window: &mut Window) {
        if !self.editor.camera.walk || !self.focus.is_focused(window) || !window.is_window_active()
        {
            self.stage.keys.clear();
        }
        if self.stage.keys.is_empty() {
            self.stage.tick = None;
            return;
        }
        let now = Instant::now();
        let dt = self
            .stage
            .tick
            .replace(now)
            .map_or(0., |last| now.duration_since(last).as_secs_f32().min(0.1));
        let key = |k: &str| {
            f32::from(u8::from(self.stage.keys.contains(k))) * self.editor.camera.speed * dt
        };
        self.editor.camera.translate(
            key("d") - key("a"),
            key("space") - key("shift"),
            key("w") - key("s"),
        );
        self.stage.dirty = true;
        window.request_animation_frame();
    }
    pub(super) fn walk(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.editor.camera.walk = !self.editor.camera.walk;
        self.stage.keys.clear();
        window.focus(&self.focus, cx);
        self.redraw(cx);
    }
    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<'_, Self>) {
        if self.busy.is_some() {
            return;
        }
        let key = event.keystroke.key.as_str();
        let m = event.keystroke.modifiers;
        match key {
            "f11" => window.toggle_fullscreen(),
            "v" if !m.control && !m.platform => self.walk(window, cx),
            "escape" if self.editor.camera.walk => self.walk(window, cx),
            "escape" => {
                self.editor.measure.clear();
                self.editor.selection = Arc::default();
                self.editor.anchor = None;
                self.rebuild(cx);
            }
            "z" | "y" if m.control || m.platform => self.undo(key == "y" || m.shift, cx),
            "delete" | "backspace" => self.change(None, false, cx),
            "w" | "s" | "a" | "d" | "space" if self.editor.camera.walk => {
                self.stage.keys.insert(key.to_owned());
                cx.notify();
            }
            _ => return,
        }
        cx.stop_propagation();
    }
    fn down(&mut self, e: &MouseDownEvent, window: &mut Window, cx: &mut Context<'_, Self>) {
        window.focus(&self.focus, cx);
        self.stage.drag = Some(Drag {
            button: e.button,
            last: e.position,
            moved: false,
            double: e.click_count == 2,
        });
    }
    fn drag(&mut self, e: &MouseMoveEvent, _: &mut Window, cx: &mut Context<'_, Self>) {
        let Some(d) = self.stage.drag.as_mut() else {
            return;
        };
        let delta = e.position - d.last;
        let dx = f32::from(delta.x);
        let dy = f32::from(delta.y);
        if !d.moved && dx.abs() + dy.abs() < 3. {
            return;
        }
        d.last = e.position;
        d.moved = true;
        if d.button == MouseButton::Left && !e.modifiers.shift {
            self.editor.camera.rotate(dx, dy)
        } else {
            let scale = self.editor.camera.distance / self.stage.viewport[3].max(1.);
            self.editor.camera.translate(-dx * scale, dy * scale, 0.);
        }
        self.redraw(cx);
    }
    fn up(&mut self, event: &MouseUpEvent, _: &mut Window, cx: &mut Context<'_, Self>) {
        let Some(drag) = self.stage.drag.take() else {
            return;
        };
        if drag.moved || self.editor.camera.walk || drag.button != MouseButton::Left {
            return;
        }
        if self.stage.rebuild {
            return;
        }
        let Some(scene) = &self.stage.scene else {
            return;
        };
        let [x, y, width, height] = self.stage.viewport;
        let view = self.editor.camera.view([width as u32, height as u32]);
        let (eye, dir) = ray(
            view,
            [
                (f32::from(event.position.x) - x) * 2. / width - 1.,
                1. - (f32::from(event.position.y) - y) * 2. / height,
            ],
        );
        let Some(assets) = self.assets.clone() else {
            return;
        };
        let hits = scene.pick_faces();
        let small = hits.len() < 8192;
        let pick = move || nearest(&hits, &assets, eye, dir);
        if small {
            self.pick(pick().map(|(_, block)| block), drag.double, cx);
        } else {
            self.job(
                cx,
                move |_| Ok(pick().map(|(_, block)| block)),
                move |this, hit, cx| this.pick(hit, drag.double, cx),
            );
        }
    }
    fn wheel(&mut self, e: &ScrollEvent, window: &mut Window, cx: &mut Context<'_, Self>) {
        let delta = f32::from(e.delta.pixel_delta(window.line_height()).y);
        let factor = if delta > 0. { 0.85 } else { 1. / 0.85 };
        let camera = &mut self.editor.camera;
        if camera.walk {
            camera.speed = (camera.speed / factor).round().clamp(4., 60.);
        } else {
            camera.distance = (camera.distance * factor).clamp(0.12, 1e8);
        }
        self.redraw(cx);
        cx.stop_propagation();
    }
    pub(super) fn stage(&self, cx: &mut Context<'_, Self>) -> AnyElement {
        let probe = Self::viewport(self.stage.viewport, cx);
        let mut stage = div()
            .id("workshop-stage")
            .debug_selector(|| "workshop-stage".into())
            .relative()
            .flex_1()
            .min_h_0()
            .min_w(px(0.))
            .overflow_hidden()
            .mx_2()
            .rounded_lg()
            .bg(cx.theme().background)
            .cursor(CursorStyle::Crosshair)
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key))
            .on_key_up(cx.listener(|this, e: &axlauncher_ui::KeyUpEvent, _, cx| {
                this.stage.keys.remove(&e.keystroke.key);
                cx.notify();
            }))
            .on_modifiers_changed(cx.listener(Self::modifiers))
            .on_mouse_move(cx.listener(Self::drag))
            .on_scroll(cx.listener(Self::wheel))
            .child(probe);
        for button in [MouseButton::Left, MouseButton::Right, MouseButton::Middle] {
            stage = stage
                .on_mouse_down(button, cx.listener(Self::down))
                .on_mouse_up(button, cx.listener(Self::up))
                .on_mouse_up_out(button, cx.listener(|this, _, _, _| this.stage.drag = None));
        }
        stage
            .when_some(self.stage.image.clone(), |s, im| {
                s.child(img(im).absolute().inset_0().size_full())
            })
            .when(self.editor.camera.walk, |s| {
                s.child(
                    div()
                        .absolute()
                        .inset_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .child("+"),
                )
            })
            .into_any_element()
    }
}

impl Workshop {
    fn viewport(current: [f32; 4], cx: &Context<'_, Self>) -> impl IntoElement {
        let resize = cx.listener(|this, new: &[f32; 4], _, cx| {
            this.stage.viewport = *new;
            this.redraw(cx);
        });
        viewport_probe(current, resize)
    }
}
fn straighten(pixels: &mut image::RgbaImage) {
    for [b, g, r, a] in pixels.as_chunks_mut::<4>().0 {
        if *a == 0 || *a == 255 {
            continue;
        }
        for channel in [r, g, b] {
            *channel = (u16::from(*channel) * 255 / u16::from(*a)).min(255) as u8;
        }
    }
}
impl Workshop {
    fn modifiers(
        &mut self,
        e: &axlauncher_ui::ModifiersChangedEvent,
        _: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if e.modifiers.shift {
            self.stage.keys.insert("shift".into());
        } else {
            self.stage.keys.remove("shift");
        }
        cx.notify();
    }
    fn receive(
        &mut self,
        generation: &Arc<()>,
        scene: Scene,
        frame: Result<image::RgbaImage, String>,
        cx: &mut Context<'_, Self>,
    ) {
        if !Arc::ptr_eq(generation, &self.stage.generation) {
            return;
        }
        self.stage.scene = Some(scene);
        if !self.stage.rebuild {
            self.present(frame, cx);
        }
        cx.notify();
    }
}
fn nearest(
    hits: &[(Block, axlauncher_render::structure::Face)],
    assets: &Assets,
    eye: V,
    dir: V,
) -> Option<(f32, Block)> {
    hits.iter()
        .filter_map(|&(block, face)| {
            let (distance, u, v) = hit(face, eye, dir)?;
            assets.opaque(face, u, v).then_some(())?;
            Some((distance, block))
        })
        .min_by(|left, block| left.0.total_cmp(&block.0))
}

fn viewport_probe(
    current: [f32; 4],
    resize: impl FnOnce(&[f32; 4], &mut Window, &mut axlauncher_ui::App) + 'static,
) -> impl IntoElement {
    canvas(
        move |b, window, cx| {
            let next = [b.origin.x, b.origin.y, b.size.width, b.size.height].map(f32::from);
            if next != current {
                window.defer(cx, move |window, cx| resize(&next, window, cx));
            }
        },
        |_, (), _, _| {},
    )
    .absolute()
    .size_full()
}
