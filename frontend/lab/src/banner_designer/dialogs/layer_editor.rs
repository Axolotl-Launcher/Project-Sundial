// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Layer editor dialog: pick a dye, then the pattern it paints.

use crate::banner_designer::widgets::{color_grid, color_swatch, framed_preview, section};
use crate::banner_designer::{BannerDesigner, Dialog};
use crate::i18n::tr;
use axlauncher_core::desktop::banner_designer::{
    BANNER_PATTERN_CATEGORIES, BannerDesign, BannerLayer, BannerPattern, DyeColor,
    pattern_definition, patterns_in_category,
};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, AnyElement, App, Context, DesignIcon, DialogFooter, Div, FontWeight, QuietDialog,
    ScrollableElement, SurfaceLevels, WeakEntity, Window, div, h_flex, open_quiet_dialog,
    primary_button, px, search_input, v_flex,
};

impl BannerDesigner {
    pub(crate) fn show_layer_editor(
        &mut self,
        editing: Option<usize>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        BannerDesigner::show_layer_editor_dialog(self, editing, window, cx);
    }

    fn set_layer_color(&mut self, color: DyeColor, cx: &mut Context<'_, Self>) {
        self.layer_color = color;
        cx.notify();
    }

    fn set_layer_pattern(&mut self, pattern: BannerPattern, cx: &mut Context<'_, Self>) {
        self.layer_pattern = pattern;
        cx.notify();
    }

    fn submit_layer(&mut self, cx: &mut Context<'_, Self>) {
        let pattern = self.layer_pattern;
        let color = self.layer_color;
        self.apply_layer(pattern, color, cx);
    }
}

impl BannerDesigner {
    fn show_layer_editor_dialog(
        this: &mut Self,
        editing: Option<usize>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let Some(design) = &this.design else {
            return;
        };
        this.dialog = Some(Dialog::LayerEditor);
        this.editing_layer = editing.filter(|index| *index < design.layers.len());
        match this
            .editing_layer
            .and_then(|index| design.layers.get(index))
        {
            Some(layer) => {
                this.layer_color = layer.color;
                this.layer_pattern = layer.pattern;
            }
            None => {
                this.layer_color = DyeColor::Black;
                this.layer_pattern = BannerPattern::StripeBottom;
            }
        }
        this.layer_search
            .update(cx, |input, cx| input.set_value("", window, cx));
        this.images.clear(cx);
        let view = cx.entity().downgrade();
        open_quiet_dialog(window, cx, move |dialog, _, cx| {
            BannerDesigner::build_layer_dialog(dialog, &view, cx)
        });
    }
}

impl BannerDesigner {
    fn build_layer_dialog(
        dialog: QuietDialog,
        view: &WeakEntity<Self>,
        cx: &mut App,
    ) -> QuietDialog {
        let Some(entity) = view.upgrade() else {
            return dialog;
        };
        let this = entity.read(cx);
        let Some(design) = this.design.clone() else {
            return dialog;
        };
        let editing = this.editing_layer.is_some();
        let cancel = BannerDesigner::cancel_button(
            "banner-layer-cancel",
            "banner-designer.layer-editor.cancel",
            view.clone(),
            cx,
        );
        let confirm = primary_button("banner-layer-confirm", false, cx)
            .icon(DesignIcon::Plus)
            .label(tr(
                cx,
                if editing {
                    "banner-designer.layer-editor.save"
                } else {
                    "banner-designer.layer-editor.add"
                },
            ))
            .on_click({
                let view = view.clone();
                move |_, window, cx| BannerDesigner::confirm_layer(&view, window, cx)
            });
        let closed = view.clone();
        dialog
            .title(tr(
                cx,
                if editing {
                    "banner-designer.layer-editor.edit-title"
                } else {
                    "banner-designer.layer-editor.add-title"
                },
            ))
            .w(px(928.))
            .child(BannerDesigner::layer_body(this, &design, view.clone(), cx))
            .footer(DialogFooter::new().child(cancel).child(confirm))
            .on_close(move |_, _, cx| BannerDesigner::close_dialog_view(&closed, cx))
    }
}

impl BannerDesigner {
    fn confirm_layer(view: &WeakEntity<Self>, window: &mut Window, cx: &mut App) {
        BannerDesigner::close_after(view, window, cx, |this, cx| this.submit_layer(cx));
    }
}

impl BannerDesigner {
    fn layer_body(this: &Self, design: &BannerDesign, view: WeakEntity<Self>, cx: &App) -> Div {
        let surfaces = SurfaceLevels::current(cx);
        let pending = BannerLayer {
            pattern: this.layer_pattern,
            color: this.layer_color,
        };
        let preview_design = design.with_layer_replaced(this.editing_layer, pending);
        let color_view = view.clone();
        let left = v_flex()
            .w(px(224.))
            .flex_shrink_0()
            .gap_4()
            .child(
                v_flex()
                    .items_center()
                    .gap_2()
                    .p_3()
                    .rounded_md()
                    .bg(surfaces.raised)
                    .child(framed_preview(&this.images, &preview_design, 4, cx))
                    .child(
                        h_flex()
                            .gap(px(6.))
                            .items_center()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child(color_swatch(this.layer_color, 12., cx))
                            .child(tr(cx, super::super::names::color_key(this.layer_color))),
                    ),
            )
            .child(
                section("banner-designer.layer-editor.dye-color", cx).child(color_grid(
                    "banner-layer-color",
                    this.layer_color,
                    &this.items,
                    false,
                    move |color, _, cx| BannerDesigner::pick_layer_color(&color_view, color, cx),
                    cx,
                )),
            );
        let right = v_flex()
            .flex_1()
            .min_w_0()
            .gap_3()
            .child(
                search_input(&this.layer_search, false, false, cx)
                    .id("banner-pattern-search")
                    .w_full(),
            )
            .child(BannerDesigner::pattern_gallery(this, design, view, cx));
        h_flex().items_start().gap_5().child(left).child(right)
    }
}

impl BannerDesigner {
    fn pick_layer_color(view: &WeakEntity<Self>, color: DyeColor, cx: &mut App) {
        if let Some(entity) = view.upgrade() {
            entity.update(cx, |this, cx| this.set_layer_color(color, cx));
        }
    }
}

impl BannerDesigner {
    fn pick_layer_pattern(view: &WeakEntity<Self>, pattern: BannerPattern, cx: &mut App) {
        if let Some(entity) = view.upgrade() {
            entity.update(cx, |this, cx| this.set_layer_pattern(pattern, cx));
        }
    }
}

impl BannerDesigner {
    pub(crate) fn pattern_matches(
        pattern: BannerPattern,
        category_name: &str,
        query: &str,
        cx: &App,
    ) -> bool {
        if query.is_empty() {
            return true;
        }
        let name = tr(cx, super::super::names::pattern_key(pattern)).to_lowercase();
        let id = pattern_definition(pattern).id.to_lowercase();
        name.contains(query) || id.contains(query) || category_name.to_lowercase().contains(query)
    }
}

impl BannerDesigner {
    fn pattern_grid(
        this: &Self,
        design: &BannerDesign,
        view: WeakEntity<Self>,
        patterns: Vec<BannerPattern>,
        cx: &App,
    ) -> Div {
        let mut grid = div().flex().flex_wrap().gap_2().w_full();
        for pattern in patterns {
            grid = grid.child(Self::pattern_tile(this, design, pattern, view.clone(), cx));
        }
        grid
    }

    fn pattern_category_group(
        this: &Self,
        design: &BannerDesign,
        view: WeakEntity<Self>,
        category: axlauncher_core::desktop::banner_designer::BannerPatternCategory,
        query: &str,
        cx: &App,
    ) -> Option<Div> {
        let category_name = tr(cx, super::super::names::category_key(category));
        let patterns = patterns_in_category(category)
            .into_iter()
            .filter(|pattern| Self::pattern_matches(*pattern, category_name, query, cx))
            .collect::<Vec<_>>();
        if patterns.is_empty() {
            return None;
        }
        Some(
            v_flex()
                .gap_2()
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(cx.theme().muted_foreground)
                        .child(category_name),
                )
                .child(Self::pattern_grid(this, design, view, patterns, cx)),
        )
    }

    fn pattern_groups(
        this: &Self,
        design: &BannerDesign,
        view: WeakEntity<Self>,
        query: &str,
        cx: &App,
    ) -> (Vec<Div>, bool) {
        let groups = BANNER_PATTERN_CATEGORIES
            .into_iter()
            .filter_map(|category| {
                Self::pattern_category_group(this, design, view.clone(), category, query, cx)
            })
            .collect::<Vec<_>>();
        let any = !groups.is_empty();
        (groups, any)
    }

    fn pattern_gallery(
        this: &Self,
        design: &BannerDesign,
        view: WeakEntity<Self>,
        cx: &App,
    ) -> AnyElement {
        let query = this.layer_search.read(cx).value().trim().to_lowercase();
        let (groups, any) = Self::pattern_groups(this, design, view, &query, cx);
        let mut list = v_flex().gap_3().children(groups);
        if !any {
            list = list.child(
                div()
                    .w_full()
                    .py(px(160.))
                    .text_center()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child(tr(cx, "banner-designer.layer-editor.empty")),
            );
        }
        div()
            .id("banner-pattern-list")
            .w_full()
            .h(px(392.))
            .overflow_y_scrollbar()
            .pr_1()
            .child(list)
            .into_any_element()
    }
}

impl BannerDesigner {
    fn pattern_tile(
        this: &Self,
        design: &BannerDesign,
        pattern: BannerPattern,
        view: WeakEntity<Self>,
        cx: &App,
    ) -> AnyElement {
        let surfaces = SurfaceLevels::current(cx);
        let selected = pattern == this.layer_pattern;
        let tile = BannerDesign {
            base_color: design.base_color,
            layers: vec![BannerLayer {
                pattern,
                color: this.layer_color,
            }],
        };
        let name = tr(cx, super::super::names::pattern_key(pattern));
        div()
            .id(("banner-pattern", pattern as usize))
            .w(px(88.))
            .flex()
            .flex_col()
            .items_center()
            .gap_2()
            .p_2()
            .rounded_md()
            .border_1()
            .border_color(if selected {
                cx.theme().primary
            } else {
                surfaces.border
            })
            .bg(if selected {
                surfaces.accent_soft
            } else {
                surfaces.raised
            })
            .cursor_pointer()
            .hover(move |style| style.bg(surfaces.overlay))
            .on_click(move |_, _, cx| BannerDesigner::pick_layer_pattern(&view, pattern, cx))
            .child(framed_preview(&this.images, &tile, 2, cx))
            .child(
                div()
                    .w_full()
                    .text_center()
                    .text_size(px(11.))
                    .line_height(px(14.))
                    .text_color(cx.theme().muted_foreground)
                    .child(name),
            )
            .into_any_element()
    }
}
