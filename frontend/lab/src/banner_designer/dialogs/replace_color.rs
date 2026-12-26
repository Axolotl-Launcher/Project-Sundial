// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Replace colors dialog: pick colors in use, then the dye they become.

mod body;
use crate::banner_designer::{BannerDesigner, Dialog};
use crate::i18n::tr;
use axlauncher_core::desktop::banner_designer::{
    BannerColorReplaceOptions, BannerColorUsage, BannerDesign, DyeColor, describe_color_usage,
};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    App, Context, DialogFooter, QuietDialog, WeakEntity, Window, library, open_quiet_dialog,
    primary_button, px,
};

impl BannerDesigner {
    pub(crate) fn show_replace_colors(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        BannerDesigner::show_replace_colors_dialog(self, window, cx);
    }

    fn toggle_replace_color(&mut self, color: DyeColor, cx: &mut Context<'_, Self>) {
        let Some(index) = self
            .replace_selected
            .iter()
            .position(|entry| *entry == color)
        else {
            self.add_replace_color(color);
            cx.notify();
            return;
        };
        self.replace_selected.remove(index);
        cx.notify();
    }

    fn add_replace_color(&mut self, color: DyeColor) {
        self.replace_selected.push(color);
        if self
            .design
            .as_ref()
            .is_some_and(|design| design.base_color == color)
        {
            self.replace_include_base = true;
        }
    }

    fn toggle_replace_all(&mut self, cx: &mut Context<'_, Self>) {
        let usage = self
            .design
            .as_ref()
            .map(BannerDesigner::usage_rows)
            .unwrap_or_default();
        let all = !usage.is_empty()
            && usage
                .iter()
                .all(|row| self.replace_selected.contains(&row.color));
        self.replace_selected = if all {
            Vec::new()
        } else {
            usage.into_iter().map(|row| row.color).collect()
        };
        if !all {
            self.replace_include_base = true;
        }
        cx.notify();
    }

    fn set_replace_target(&mut self, color: DyeColor, cx: &mut Context<'_, Self>) {
        self.replace_target = color;
        cx.notify();
    }

    fn set_replace_include_base(&mut self, include: bool, cx: &mut Context<'_, Self>) {
        self.replace_include_base = include;
        cx.notify();
    }

    fn apply_replace(&mut self, cx: &mut Context<'_, Self>) {
        let options = BannerColorReplaceOptions {
            colors: self.replace_selected.clone(),
            target: self.replace_target,
            include_base: Some(self.replace_include_base),
        };
        self.replace_colors(options, cx);
    }
}

impl BannerDesigner {
    pub(crate) fn usage_rows(design: &BannerDesign) -> Vec<BannerColorUsage> {
        describe_color_usage(design)
            .into_iter()
            .filter(|usage| usage.layers > 0)
            .collect()
    }
}

impl BannerDesigner {
    fn show_replace_colors_dialog(
        this: &mut Self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let Some(design) = this.design.clone() else {
            return;
        };
        this.dialog = Some(Dialog::ReplaceColors);
        let usage = BannerDesigner::usage_rows(&design);
        this.replace_selected = usage.iter().map(|row| row.color).collect();
        this.replace_target = DyeColor::ALL
            .into_iter()
            .find(|color| usage.iter().all(|row| row.color != *color))
            .unwrap_or(DyeColor::White);
        this.replace_include_base = true;
        let view = cx.entity().downgrade();
        open_quiet_dialog(window, cx, move |dialog, _, cx| {
            BannerDesigner::build_replace_dialog(dialog, &view, cx)
        });
    }
}

impl BannerDesigner {
    fn build_replace_dialog(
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
        let usage = BannerDesigner::usage_rows(&design);
        let all_selected = !usage.is_empty()
            && usage
                .iter()
                .all(|row| this.replace_selected.contains(&row.color));
        let can_apply = !this.replace_selected.is_empty()
            && this
                .replace_selected
                .iter()
                .any(|color| *color != this.replace_target);
        let toggle = library::button("banner-replace-toggle", library::Tone::Plain, cx)
            .compact()
            .label(tr(
                cx,
                if all_selected {
                    "banner-designer.replace-color.clear"
                } else {
                    "banner-designer.replace-color.select-all"
                },
            ))
            .on_click({
                let view = view.clone();
                move |_, _, cx| BannerDesigner::toggle_all_replace(&view, cx)
            });
        let cancel = BannerDesigner::cancel_button(
            "banner-replace-cancel",
            "banner-designer.replace-color.cancel",
            view.clone(),
            cx,
        );
        let confirm = primary_button("banner-replace-confirm", !can_apply, cx)
            .label(tr(cx, "banner-designer.replace-color.confirm"))
            .on_click({
                let view = view.clone();
                move |_, window, cx| BannerDesigner::confirm_replace(&view, window, cx)
            });
        let closed = view.clone();
        dialog
            .title(tr(cx, "banner-designer.replace-color.title"))
            .w(px(576.))
            .child(BannerDesigner::replace_body(
                this,
                &design,
                usage,
                toggle,
                view.clone(),
                cx,
            ))
            .footer(DialogFooter::new().child(cancel).child(confirm))
            .on_close(move |_, _, cx| BannerDesigner::close_dialog_view(&closed, cx))
    }
}

impl BannerDesigner {
    fn toggle_all_replace(view: &WeakEntity<Self>, cx: &mut App) {
        if let Some(entity) = view.upgrade() {
            entity.update(cx, |this, cx| this.toggle_replace_all(cx));
        }
    }
}

impl BannerDesigner {
    fn confirm_replace(view: &WeakEntity<Self>, window: &mut Window, cx: &mut App) {
        BannerDesigner::close_after(view, window, cx, |this, cx| this.apply_replace(cx));
    }
}
