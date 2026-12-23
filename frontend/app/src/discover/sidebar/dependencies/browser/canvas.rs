// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Graph viewport. Project artwork and focus stay in GPUI's normal element tree.

use super::{Browser, RelationKind, Resolution, style, tr};

use axlauncher_ui::{
    ActiveTheme, App, Bounds, Button, ButtonVariants, Context, CursorStyle, Div, FontWeight, Hsla,
    IntoElement, KeyDownEvent, MouseButton, MouseMoveEvent, PathBuilder, Pixels, Point,
    ScrollEvent, Window, WindowExt, canvas, div, fill, img, point, prelude::*, project_icon_image,
    px, relative, size, v_flex,
};

impl Browser {
    pub(super) fn zoom(&mut self, factor: f32, cx: &mut Context<'_, Self>) {
        self.camera.zoom_center(&self.layout, factor);
        cx.notify();
    }

    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<'_, Self>) {
        if event.keystroke.modifiers.modified() {
            return;
        }
        let step = window.rem_size() * 2.;
        match event.keystroke.key.as_str() {
            "up" => self.camera.pan(point(px(0.), step)),
            "down" => self.camera.pan(point(px(0.), -step)),
            "left" => self.camera.pan(point(step, px(0.))),
            "right" => self.camera.pan(point(-step, px(0.))),
            "+" | "=" => self.zoom(1.25, cx),
            "-" => self.zoom(0.8, cx),
            "0" => self.camera.reset(),
            _ => return,
        }
        cx.stop_propagation();
        cx.notify();
    }

    fn scroll(&mut self, event: &ScrollEvent, window: &mut Window, cx: &mut Context<'_, Self>) {
        let delta = event.delta.pixel_delta(window.rem_size()).y / window.rem_size();
        self.camera
            .zoom_at(&self.layout, event.position, 1.1_f32.powf(delta));
        cx.stop_propagation();
        cx.notify();
    }

    fn pan(&mut self, event: &MouseMoveEvent, _: &mut Window, cx: &mut Context<'_, Self>) {
        if self.camera.dragging() && event.dragging() {
            self.camera.drag_to(event.position);
            cx.notify();
        }
    }

    pub(super) fn stage(
        &self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> impl IntoElement + use<> {
        let scale = self.camera.scale(&self.layout);
        let center = self.camera.origin();
        let nodes = self
            .layout
            .positions
            .iter()
            .map(|(&index, &pos)| self.node(index, center + pos * scale, scale, window, cx))
            .collect::<Vec<_>>();
        let ring = cx.theme().ring;
        div()
            .id("dependency-graph")
            .debug_selector(|| "dependency-graph".into())
            .absolute()
            .inset_0()
            .overflow_hidden()
            .track_focus(&self.focus)
            .border_1()
            .border_color(ring.opacity(0.))
            .focus_visible(move |s| s.border_color(ring))
            .cursor(if self.camera.dragging() {
                CursorStyle::ClosedHand
            } else {
                CursorStyle::OpenHand
            })
            .on_key_down(cx.listener(Self::key))
            .on_scroll(cx.listener(Self::scroll))
            .on_pinch(
                cx.listener(|view, event: &axlauncher_ui::PinchEvent, _, cx| {
                    view.camera
                        .zoom_at(&view.layout, event.position, 1. + event.delta);
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|view, event: &axlauncher_ui::MouseDownEvent, window, cx| {
                    view.focus.focus(window, cx);
                    view.camera.grab(event.position);
                    cx.notify();
                }),
            )
            .on_mouse_move(cx.listener(Self::pan))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|view, _, _, cx| {
                    view.camera.release();
                    cx.notify();
                }),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|view, _, _, cx| {
                    view.camera.release();
                    cx.notify();
                }),
            )
            .child(self.lines(cx))
            .children(nodes)
    }

    fn lines(&self, cx: &Context<'_, Self>) -> impl IntoElement + use<> {
        let last = self.camera.bounds();
        let resize = cx.listener(|view, bounds: &Bounds<Pixels>, _, cx| {
            view.camera.resize(*bounds);
            cx.notify();
        });
        let view = cx.entity();
        canvas(
            move |area, window, cx| {
                sync_bounds(last, area, window, cx, resize);
            },
            move |area, (), window, cx| view.read(cx).draw_links(area, window, cx),
        )
        .size_full()
    }

    fn draw_links(&self, area: Bounds<Pixels>, window: &mut Window, cx: &App) {
        let scale = self.camera.scale(&self.layout);
        let center = area.origin + self.camera.origin();
        dots(area, window, cx);
        for edge in &self.layout.edges {
            let start = center + self.layout.positions[&edge.from] * scale;
            let end = center + self.layout.positions[&edge.to] * scale;
            let (_, color) = style(edge.kind, cx);
            let active = self.hovered.is_none_or(|i| i == edge.from || i == edge.to);
            let color = color.opacity(edge_opacity(active));
            arrow(start, end, radius(edge.to, scale), edge.kind, color, window);
        }
    }

    fn node(
        &self,
        index: usize,
        position: Point<Pixels>,
        scale: f32,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Div {
        let node = self.graph.node(index);
        let project = &node.project;
        let radius = radius(index, scale);
        let width = px(140.) * scale.min(1.);
        let icon = self.icon(index, radius, window, cx);
        let node = v_flex()
            .absolute()
            .left(position.x - width / 2.)
            .top(position.y - radius)
            .w(width)
            .items_center()
            .gap_1();
        let node = node.child(icon);
        if scale < 0.35 {
            return node;
        }
        let above = self.layout.positions[&index].y < self.layout.positions[&0].y - px(1.);
        let name = div()
            .when(above, |s| s.absolute().bottom(relative(1.)).mb_1())
            .max_w_full()
            .truncate()
            .rounded_sm()
            .px_1()
            .bg(cx.theme().background.opacity(0.9))
            .text_color(cx.theme().foreground)
            .text_xs()
            .when(index == 0, |s| {
                s.font_weight(FontWeight::SEMIBOLD).text_sm()
            })
            .child(project.name.clone());
        node.child(name)
    }

    fn icon(
        &self,
        index: usize,
        radius: Pixels,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> axlauncher_ui::AnyElement {
        let project = &self.graph.node(index).project;
        let image = project
            .icon_url
            .as_deref()
            .and_then(|url| self.browse.images.load(url, window, cx))
            .map(img);
        let art = project_icon_image(image, radius, cx);
        let color = if index == 0 || self.hovered == Some(index) {
            cx.theme().primary
        } else {
            cx.theme().border
        };
        let icon = div()
            .size(radius * 2.)
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .bg(cx.theme().group_box)
            .rounded_full()
            .border_1()
            .border_color(color)
            .overflow_hidden()
            .child(art);
        let Some(id) = project.id.clone().filter(|_| index != 0) else {
            return icon.into_any_element();
        };
        let open = self.browse.open.clone();
        let provider = self.browse.provider;
        let label = self.caption(index, cx);
        Button::new(("graph-node", index))
            .ghost()
            .p_0()
            .size(radius * 2.)
            .rounded_full()
            .cursor_pointer()
            .accessibility_label(label.clone())
            .tooltip(label)
            .on_hover(cx.listener(move |view, over, _, cx| view.highlight(index, *over, cx)))
            .debug_selector(move || format!("graph-node:{index}"))
            .child(icon)
            .on_click(move |_, window, cx| {
                window.close_dialog(cx);
                open(provider, id.clone(), window, cx);
            })
            .into_any_element()
    }

    fn highlight(&mut self, index: usize, over: bool, cx: &mut Context<'_, Self>) {
        if over || self.hovered == Some(index) {
            self.hovered = over.then_some(index);
            cx.notify();
        }
    }

    fn caption(&self, index: usize, cx: &App) -> String {
        let node = self.graph.node(index);
        let detail = match &node.state {
            Resolution::Loaded(number) => Some(number.as_str()),
            Resolution::Failed => Some(tr(cx, "discover.related.failed")),
            Resolution::NoMatch => Some(tr(cx, "discover.related.no-match")),
            Resolution::Unloaded => node.pin.as_deref(),
        };
        let mut label = node.project.name.clone();
        if let Some(version) = detail {
            label.push_str(" · ");
            label.push_str(version);
        }
        let kinds = self
            .layout
            .edges
            .iter()
            .filter(|e| e.to == index)
            .map(|e| e.kind)
            .collect::<std::collections::BTreeSet<_>>();
        let labels = kinds
            .into_iter()
            .map(|kind| tr(cx, style(kind, cx).0))
            .collect::<Vec<_>>();
        if !labels.is_empty() {
            label.push_str(" · ");
            label.push_str(&labels.join(tr(cx, "discover.list-separator")));
        }
        label
    }
}

fn sync_bounds(
    last: Bounds<Pixels>,
    area: Bounds<Pixels>,
    window: &mut Window,
    cx: &mut App,
    resize: impl FnOnce(&Bounds<Pixels>, &mut Window, &mut App) + 'static,
) {
    if last != area {
        window.defer(cx, move |window, cx| resize(&area, window, cx));
    }
}

fn radius(index: usize, scale: f32) -> Pixels {
    px(if index == 0 { 30. } else { 21. }) * scale.clamp(0.35, 1.5)
}

fn dots(area: Bounds<Pixels>, window: &mut Window, cx: &App) {
    let color = cx.theme().muted_foreground.opacity(0.17);
    let mut x = area.left() + px(12.);
    while x < area.right() {
        let mut y = area.top() + px(12.);
        while y < area.bottom() {
            window.paint_quad(fill(
                Bounds::new(point(x, y), size(px(1.5), px(1.5))),
                color,
            ));
            y += px(24.);
        }
        x += px(24.);
    }
}

fn edge_opacity(active: bool) -> f32 {
    if active { 1. } else { 0.15 }
}

fn arrow(
    start: Point<Pixels>,
    end: Point<Pixels>,
    radius: Pixels,
    kind: RelationKind,
    color: Hsla,
    window: &mut Window,
) {
    let delta = end - start;
    let length = delta.magnitude() as f32;
    if length <= f32::from(radius) {
        return;
    }
    let direction = delta * (1. / length);
    let tip = end - direction * (f32::from(radius) + 2.);
    let mut line = PathBuilder::stroke(px(1.4));
    if matches!(kind, RelationKind::Optional | RelationKind::Tool) {
        line = line.dash_array(&[px(5.), px(4.)]);
    }
    line.move_to(start);
    line.line_to(tip);
    paint(line, color.opacity(0.75), window);
    let base = tip - direction * 6.;
    let side = point(-direction.y, direction.x) * 3.;
    let mut head = PathBuilder::fill();
    head.move_to(tip);
    head.line_to(base + side);
    head.line_to(base - side);
    head.close();
    paint(head, color, window);
}

fn paint(path: PathBuilder, color: Hsla, window: &mut Window) {
    match path.build() {
        Ok(path) => window.paint_path(path, color),
        Err(error) => tracing::debug!(%error, "Could not paint dependency edge"),
    }
}
