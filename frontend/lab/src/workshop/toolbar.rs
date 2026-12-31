// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use axlauncher_ui::{
    DesignIcon, Disableable, Div, Icon, IconName, QuietTabs, SurfaceLevels, div, h_flex, library,
    prelude::*, square_icon_button, v_flex,
};
impl Workshop {
    pub(super) fn open_actions(&self, compact: bool, cx: &Context<'_, Self>) -> Div {
        let open = if compact {
            square_icon_button(
                "workshop.open",
                DesignIcon::FolderOpen,
                tr(cx, "workshop.open"),
                false,
                cx,
            )
        } else {
            primary_button("workshop.open", false, cx)
                .icon(DesignIcon::FolderOpen)
                .label(tr(cx, "workshop.open"))
        };
        let mut row = h_flex()
            .gap_2()
            .flex_wrap()
            .child(open.on_click(cx.listener(|this, _, _, cx| this.choose(cx))));
        if self.root.is_none() {
            return row;
        }
        let instances = if compact {
            square_icon_button(
                "workshop.instances",
                DesignIcon::Boxes,
                tr(cx, "workshop.instances"),
                self.panel == Panel::Files,
                cx,
            )
        } else {
            secondary_button("workshop.instances", false, cx)
                .icon(DesignIcon::Boxes)
                .label(tr(cx, "workshop.instances"))
        };
        row =
            row.child(instances.on_click(cx.listener(|this, _, window, cx| this.list(window, cx))));
        row
    }
    pub(super) fn toolbar(&self, cx: &Context<'_, Self>) -> Div {
        let mut row = h_flex().justify_end().gap_2();
        if self.editor.doc.is_none() && self.panel == Panel::Files {
            row = row.child(
                self.tab_button(Panel::Edit, "workshop.close", cx)
                    .icon(IconName::Close),
            );
        }
        if self.editor.doc.is_none() || self.editor.camera.walk {
            return row;
        }
        let mut history = library::track(cx);
        for (key, icon, redo, disabled) in [
            (
                "workshop.undo",
                IconName::Undo,
                false,
                self.editor.undo.is_empty(),
            ),
            (
                "workshop.redo",
                IconName::Redo,
                true,
                self.editor.redo.is_empty(),
            ),
        ] {
            history = history.child(
                square_icon_button(key, icon, tr(cx, key), false, cx)
                    .disabled(disabled)
                    .on_click(cx.listener(move |this, _, _, cx| this.undo(redo, cx))),
            );
        }
        row.child(self.open_actions(true, cx))
            .child(history)
            .child(
                square_icon_button(
                    "workshop.inspector",
                    IconName::PanelRight,
                    tr(cx, "workshop.inspector"),
                    !self.collapsed,
                    cx,
                )
                .on_click(cx.listener(|this, _, window, cx| {
                    this.collapsed = !this.collapsed;
                    window.focus(&this.focus, cx);
                    cx.notify();
                })),
            )
            .child(
                primary_button("workshop.export", false, cx)
                    .icon(DesignIcon::Download)
                    .label(tr(cx, "workshop.export"))
                    .on_click(
                        cx.listener(|this, _, window, cx| this.tab(Panel::Export, window, cx)),
                    ),
            )
    }
    pub(super) fn tools(&self, cx: &Context<'_, Self>) -> Div {
        let camera = self.editor.camera;
        let mut row = h_flex().gap_1().flex_shrink_0().px_2().py_2().text_sm();
        if camera.walk {
            row = row.child(format!("{:.1} m/s", camera.speed));
        } else {
            row = row.child(self.tool_tabs(cx));
        }
        let mode = if camera.walk {
            "workshop.orbit"
        } else {
            "workshop.walk"
        };
        row.child(div().flex_1())
            .child(
                square_icon_button("walk", DesignIcon::Compass, tr(cx, mode), camera.walk, cx)
                    .on_click(cx.listener(|this, _, window, cx| this.walk(window, cx))),
            )
            .child(
                square_icon_button(
                    "workshop.fullscreen",
                    DesignIcon::Expand,
                    tr(cx, "workshop.fullscreen"),
                    false,
                    cx,
                )
                .on_click(|_, window, _| window.toggle_fullscreen()),
            )
    }
    pub(super) fn camera_controls(&self, cx: &Context<'_, Self>) -> Div {
        let levels = SurfaceLevels::current(cx);
        let mut rail = v_flex()
            .absolute()
            .top_2()
            .right_4()
            .p_1()
            .gap_1()
            .rounded_lg()
            .bg(levels.raised)
            .shadow(levels.float_shadow(cx));
        for (key, icon, active) in [
            ("workshop.reset", DesignIcon::RotateCcw, false),
            (
                "workshop.projection",
                DesignIcon::Box,
                self.editor.camera.ortho,
            ),
            (
                "workshop.grid",
                DesignIcon::LayoutGrid,
                self.editor.filter.grid,
            ),
        ] {
            rail = rail.child(
                square_icon_button(key, icon, tr(cx, key), active, cx)
                    .on_click(cx.listener(move |this, _, _, cx| this.toggle(key, cx))),
            );
        }
        rail
    }
    pub(super) fn toggle(&mut self, key: &str, cx: &mut Context<'_, Self>) {
        let editor = &mut self.editor;
        let f = &mut editor.filter;
        match key {
            "workshop.projection" => editor.camera.ortho = !editor.camera.ortho,
            "workshop.grid" => f.grid = !f.grid,
            "workshop.glass" => f.seamless = !f.seamless,
            "workshop.bounds" => f.bounds = !f.bounds,
            "workshop.translucent" => f.translucent = !f.translucent,
            _ => editor.fit(),
        }
        if matches!(key, "workshop.projection" | "workshop.reset") {
            self.redraw(cx);
        } else {
            self.rebuild(cx);
        }
    }
}
impl Editor {
    fn fit(&mut self) {
        if let Some(doc) = &self.doc {
            self.camera = Camera::fit(doc, self.filter.spacing as f32 / 100.);
        }
    }
}
impl Workshop {
    fn set_tool(&mut self, tool: Tool, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.editor.tool = tool;
        self.slides(cx);
        if matches!(tool, Tool::Measure | Tool::Spacing) {
            self.editor.selection = Arc::default();
        }
        if tool != Tool::Measure {
            self.editor.measure.clear();
        }
        self.rebuild(cx);
        self.editor.anchor = None;
        window.focus(&self.focus, cx);
        cx.notify();
    }
}

impl Workshop {
    fn tool_tabs(&self, cx: &Context<'_, Self>) -> QuietTabs {
        let tools = [Tool::Select, Tool::Box, Tool::Measure, Tool::Spacing];
        QuietTabs::segmented("workshop-tool")
            .tab(
                Some(Icon::new(DesignIcon::ScanSearch)),
                tr(cx, "workshop.select"),
            )
            .tab(Some(Icon::new(DesignIcon::Box)), tr(cx, "workshop.box"))
            .tab(
                Some(Icon::new(DesignIcon::MoveDiagonal)),
                tr(cx, "workshop.measure"),
            )
            .tab(
                Some(Icon::new(DesignIcon::Layers2)),
                tr(cx, "workshop.spacing"),
            )
            .selected_index(self.editor.tool as usize)
            .on_change(cx.listener(move |this, index: &usize, window, cx| {
                this.set_tool(tools[*index], window, cx)
            }))
    }
}
