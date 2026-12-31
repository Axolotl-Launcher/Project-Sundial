// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

mod dialogs;
mod drag;
mod edit;
mod icons;
mod images;
mod names;
mod persist;
mod sidebar;
mod start;
mod view;
mod widgets;

use crate::i18n::{tr, tr_args};
use axlauncher_core::desktop::banner_designer::{
    BannerDesign, BannerExportFormat, BannerGameVersion, BannerParseError, BannerPattern,
    BannerPresetSection, DesignHistory, DyeColor, RecentBanner,
};
use axlauncher_core::desktop::data::DataRoot;
use axlauncher_ui::px;

const DEFAULT_COLLAPSED_SECTIONS: [BannerPresetSection; 4] = [
    BannerPresetSection::Uppercase,
    BannerPresetSection::Lowercase,
    BannerPresetSection::Digits,
    BannerPresetSection::Suits,
];
use axlauncher_ui::{
    App, AppContext, Bounds, Context, Entity, FocusHandle, InputEvent, InputState, KeyDownEvent,
    MouseButton, MouseMoveEvent, Pixels, Point, ScrollHandle, TextareaState, Window,
};
use std::{cell::Cell, rc::Rc};

pub(super) const LAYER_SLOT: f32 = 104.;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Dialog {
    Create,
    Import,
    Export,
    BaseColor,
    ReplaceColors,
    LayerEditor,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum ImportMessage {
    Parse(BannerParseError),
    File,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct LayerDrag {
    pub from: usize,
    pub target: usize,
    pub offset: Point<Pixels>,
    pub pointer: Point<Pixels>,
}

pub(crate) struct BannerDesigner {
    pub(super) root: Option<DataRoot>,
    loaded_root: Option<DataRoot>,
    load_epoch: u64,
    local_epoch: u64,
    pub(super) recent: Vec<RecentBanner>,
    writes: persist::WriteQueue,
    sequence: u64,
    pub(super) design: Option<BannerDesign>,
    pub(super) history: DesignHistory,
    pub(super) editing_layer: Option<usize>,
    pub(super) dialog: Option<Dialog>,
    pub(super) create_color: DyeColor,
    pub(super) create_search: Entity<InputState>,
    pub(super) create_collapsed: Vec<BannerPresetSection>,
    pub(super) import_text: Entity<TextareaState>,
    pub(super) import_error: Option<ImportMessage>,
    import_request: u64,
    pub(super) export_format: BannerExportFormat,
    pub(super) export_version: BannerGameVersion,
    pub(super) export_copied: bool,
    pub(super) export_saved: bool,
    pub(super) export_failed: bool,
    dialog_task: Option<axlauncher_ui::Task<()>>,
    export_feedback: Option<axlauncher_ui::Task<()>>,
    pub(super) base_color: DyeColor,
    pub(super) replace_selected: Vec<DyeColor>,
    pub(super) replace_target: DyeColor,
    pub(super) replace_include_base: bool,
    pub(super) layer_color: DyeColor,
    pub(super) layer_pattern: BannerPattern,
    pub(super) layer_search: Entity<InputState>,
    pub(super) drag: Option<LayerDrag>,
    pub(super) layer_bounds: Rc<Cell<Bounds<Pixels>>>,
    pub(super) stage_bounds: Rc<Cell<Bounds<Pixels>>>,
    pub(super) layer_scroll: ScrollHandle,
    pub(super) focus: FocusHandle,
    images: images::BannerImages,
    items: Entity<icons::ItemIcons>,
    items_loading: Option<axlauncher_ui::Task<()>>,
}

impl BannerDesigner {
    pub fn new(window: &mut Window, cx: &mut Context<'_, Self>) -> Self {
        let create_search = cx.new(|cx| {
            InputState::new(window, cx).placeholder(tr(cx, "banner-designer.create.preset-search"))
        });
        cx.subscribe(&create_search, Self::input_changed).detach();
        let layer_search = cx.new(|cx| {
            InputState::new(window, cx).placeholder(tr(cx, "banner-designer.layer-editor.search"))
        });
        cx.subscribe(&layer_search, Self::input_changed).detach();
        let import_text = cx.new(|cx| {
            TextareaState::new(window, cx).placeholder(tr(cx, "banner-designer.import.placeholder"))
        });
        cx.subscribe(&import_text, Self::textarea_changed).detach();
        Self {
            root: None,
            loaded_root: None,
            load_epoch: 0,
            local_epoch: 0,
            recent: Vec::new(),
            writes: persist::WriteQueue {
                pending: std::collections::VecDeque::new(),
                running: false,
                active_root: None,
            },
            sequence: 0,
            design: None,
            history: DesignHistory::default(),
            editing_layer: None,
            dialog: None,
            create_color: DyeColor::White,
            create_search,
            create_collapsed: DEFAULT_COLLAPSED_SECTIONS.to_vec(),
            import_text,
            import_error: None,
            import_request: 0,
            export_format: BannerExportFormat::Give,
            export_version: BannerGameVersion::Modern,
            export_copied: false,
            export_saved: false,
            export_failed: false,
            dialog_task: None,
            export_feedback: None,
            base_color: DyeColor::White,
            replace_selected: Vec::new(),
            replace_target: DyeColor::White,
            replace_include_base: true,
            layer_color: DyeColor::Black,
            layer_pattern: BannerPattern::StripeBottom,
            layer_search,
            drag: None,
            layer_bounds: Rc::default(),
            stage_bounds: Rc::default(),
            layer_scroll: ScrollHandle::new(),
            focus: cx.focus_handle(),
            images: images::BannerImages::default(),
            items: cx.new(|_| icons::ItemIcons::default()),
            items_loading: None,
        }
    }

    fn textarea_changed<T>(
        _: &mut BannerDesigner,
        _: Entity<T>,
        event: &InputEvent,
        cx: &mut Context<'_, BannerDesigner>,
    ) {
        if matches!(event, InputEvent::Change) {
            cx.notify();
        }
    }

    fn input_changed(
        &mut self,
        _: Entity<InputState>,
        event: &InputEvent,
        cx: &mut Context<'_, Self>,
    ) {
        if matches!(event, InputEvent::Change) {
            cx.notify();
        }
    }

    pub fn refresh_language(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.create_search.update(cx, |input, cx| {
            input.set_placeholder(tr(cx, "banner-designer.create.preset-search"), window, cx);
        });
        self.layer_search.update(cx, |input, cx| {
            input.set_placeholder(tr(cx, "banner-designer.layer-editor.search"), window, cx);
        });
        self.import_text.update(cx, |input, cx| {
            input.set_placeholder(tr(cx, "banner-designer.import.placeholder"), window, cx);
        });
        cx.notify();
    }

    pub fn open(&mut self, root: Option<DataRoot>, cx: &mut Context<'_, Self>) {
        let changed =
            self.root.as_ref().map(DataRoot::identity) != root.as_ref().map(DataRoot::identity);
        if changed {
            self.release_items(cx);
            self.images.clear(cx);
            self.design = None;
            self.history = DesignHistory::default();
            self.editing_layer = None;
            self.release_dialog();
            self.drag = None;
            self.recent.clear();
            self.export_format = BannerExportFormat::default();
            self.export_version = BannerGameVersion::default();
            self.loaded_root = None;
        }
        self.root = root;
        if self.loaded_root.is_none() {
            self.load_recent(cx);
        }
        self.load_items(cx);
    }

    pub fn close(&mut self, cx: &mut Context<'_, Self>) {
        self.release_items(cx);
        if self.design.is_some() {
            self.remember_design(cx);
        }
        self.load_epoch += 1;
        self.root = None;
        self.loaded_root = None;
        self.design = None;
        self.history = DesignHistory::default();
        self.editing_layer = None;
        self.release_dialog();
        self.drag = None;
        self.images.clear(cx);
    }

    pub(super) fn pattern_count_label(count: usize, cx: &App) -> String {
        let key = if count == 1 {
            "banner-designer.pattern-count-one"
        } else {
            "banner-designer.pattern-count"
        };
        tr_args(cx, key, &[("count", &count.to_string())])
    }

    pub(super) fn layer_count_label(count: usize, cx: &App) -> String {
        let key = if count == 1 {
            "banner-designer.replace-color.layer-count-one"
        } else {
            "banner-designer.replace-color.layer-count"
        };
        tr_args(cx, key, &[("count", &count.to_string())])
    }

    pub(super) fn start_layer_drag(
        &mut self,
        display_index: usize,
        pointer: Point<Pixels>,
        cx: &mut Context<'_, Self>,
    ) {
        let Some(design) = &self.design else {
            return;
        };
        if design.layers.len() < 2 || display_index >= design.layers.len() {
            return;
        }
        let bounds = self.layer_bounds.get();
        let scroll = self.layer_scroll.offset();
        let card_origin = axlauncher_ui::point(
            bounds.origin.x + px(12.),
            bounds.origin.y + px(display_index as f32 * LAYER_SLOT) - scroll.y,
        );
        self.drag = Some(LayerDrag {
            from: display_index,
            target: display_index,
            offset: pointer - card_origin,
            pointer,
        });
        cx.notify();
    }

    pub(super) fn drag_layer(
        &mut self,
        event: &MouseMoveEvent,
        _: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let Some(drag) = &mut self.drag else {
            return;
        };
        if event.pressed_button != Some(MouseButton::Left) {
            self.drag = None;
            cx.notify();
            return;
        }
        let Some(design) = &self.design else {
            return;
        };
        let len = design.layers.len();
        if len == 0 {
            return;
        }
        let bounds = self.layer_bounds.get();
        let scroll = self.layer_scroll.offset();
        let content_y = f32::from(event.position.y - bounds.origin.y) + f32::from(scroll.y);
        let slot = ((content_y + LAYER_SLOT / 2.) / LAYER_SLOT).floor();
        let target = (slot.max(0.) as usize).min(len - 1);
        drag.pointer = event.position;
        if drag.target != target {
            drag.target = target;
        }
        cx.notify();
    }

    pub(super) fn end_layer_drag(&mut self, cx: &mut Context<'_, Self>) {
        let Some(drag) = self.drag.take() else {
            return;
        };
        if drag.from != drag.target {
            self.reorder(drag.from, drag.target, cx);
        } else {
            cx.notify();
        }
    }

    fn key_down(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<'_, Self>) {
        if self.dialog.is_some() || self.design.is_none() {
            return;
        }
        let modifiers = &event.keystroke.modifiers;
        if (!modifiers.control && !modifiers.platform) || modifiers.alt {
            return;
        }
        match event.keystroke.key.as_str() {
            "z" if modifiers.shift => self.redo(cx),
            "z" => self.undo(cx),
            "y" => self.redo(cx),
            _ => return,
        }
        cx.stop_propagation();
    }
}

#[cfg(test)]
#[path = "../../../tests/frontend/lab/src/banner_designer.rs"]
mod tests;
