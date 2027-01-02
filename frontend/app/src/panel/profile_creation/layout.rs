// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, Button, Context, DesignIcon, Disableable, Div, IntoElement, Label, PageLayout,
    Render, Sizable, Window, h_flex,
    library::{self, Tone},
    page_scroll, px, v_flex,
};

use super::{CatalogStatus, ProfileCreation};
use crate::i18n::tr;

impl Render for ProfileCreation {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let disabled = self.disabled();
        if self.upgrading {
            return self.upgrade_fields(cx).into_any_element();
        }
        let layout = PageLayout::new(window, cx);
        let inset = layout.inset();
        let versions = self
            .version_column(disabled, cx)
            .w((layout.content_width() * 0.36).clamp(px(244.), px(380.)))
            .flex_shrink_0()
            .border_r_1()
            .border_color(cx.theme().border)
            .pr(inset)
            .pb_4();
        let fields = self.creation_fields(disabled, window, cx).px(inset).pb_4();
        let configuration = v_flex()
            .debug_selector(|| "creation-configuration".into())
            .flex_1()
            .min_w_0()
            .child(
                v_flex()
                    .debug_selector(|| "creation-fields-scroll".into())
                    .flex_1()
                    .min_h_0()
                    .child(page_scroll("creation-fields", fields)),
            )
            .child(self.creation_footer(disabled, cx).mx(inset));
        h_flex()
            .id("create-profile-form")
            .items_stretch()
            .size_full()
            .min_h_0()
            .pl(inset)
            .child(versions)
            .child(configuration)
            .into_any_element()
    }
}

impl ProfileCreation {
    fn version_column(&self, disabled: bool, cx: &mut Context<'_, Self>) -> Div {
        let column = v_flex()
            .debug_selector(|| "creation-versions".into())
            .min_w_0()
            .gap_2()
            .child(
                Label::new(tr(cx, "instances.create.minecraft.label"))
                    .id("profile-minecraft-label")
                    .text_sm(),
            );
        let column = if self.manual {
            column.child(self.minecraft_input(disabled, cx))
        } else if matches!(self.minecraft_status, CatalogStatus::Ready) {
            column.child(self.version_browser(disabled, cx))
        } else {
            let feedback = Self::minecraft_feedback(&self.minecraft_status, cx);
            column.child(page_scroll(
                "creation-version-status",
                v_flex().children(feedback),
            ))
        };
        column.child(self.version_mode_button(disabled, cx))
    }

    fn version_mode_button(&self, disabled: bool, cx: &mut Context<'_, Self>) -> Button {
        let label = if self.manual {
            tr(cx, "instances.create.browse")
        } else {
            tr(cx, "instances.create.manual")
        };
        library::button("new-profile-version-mode", Tone::Plain, cx)
            .debug_selector(|| "new-profile-version-mode".into())
            .icon(if self.manual {
                DesignIcon::List
            } else {
                DesignIcon::Pencil
            })
            .small()
            .flex_shrink_0()
            .label(label)
            .disabled(disabled)
            .on_click(cx.listener(|view, _, window, cx| view.toggle_manual_versions(window, cx)))
    }
}
