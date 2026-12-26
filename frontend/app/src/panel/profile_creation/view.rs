// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, AnyElement, App, Button, Context, Disableable, Div, IntoElement, Label,
    PageLayout, Render, SharedString, Sizable, Window, h_flex, page_scroll, rems, v_flex,
};

use crate::i18n::{interpolate, tr};
use axlauncher_ui::{
    DesignIcon, compact_select,
    library::{self, Tone},
    px, text_input,
};

use super::{CatalogStatus, LoaderCatalog, ProfileCreation};

enum LoaderNotice<'a> {
    Empty,
    Failed(&'a str),
}

impl CatalogStatus {
    fn placeholder(&self, cx: &App, idle: &'static str) -> SharedString {
        match self {
            Self::Loading => tr(cx, "instances.create.status.loading"),
            Self::Empty => tr(cx, "instances.create.status.empty"),
            Self::Failed(_) => tr(cx, "instances.create.status.failed"),
            Self::Idle | Self::Ready => idle,
        }
        .into()
    }
}

impl LoaderCatalog {
    fn notice(&self) -> Option<LoaderNotice<'_>> {
        match &self.status {
            CatalogStatus::Empty => Some(LoaderNotice::Empty),
            CatalogStatus::Failed(error) => Some(LoaderNotice::Failed(error)),
            _ => None,
        }
    }

    fn placeholder(&self, cx: &App) -> SharedString {
        self.status
            .placeholder(cx, tr(cx, "instances.create.minecraft.choose-first"))
    }
}

impl Render for ProfileCreation {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let disabled = self.disabled();
        if self.upgrading {
            return self.upgrade_fields(cx).into_any_element();
        }
        let layout = PageLayout::new(window);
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
            .child(page_scroll("creation-fields", fields))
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
    pub(super) fn disabled(&self) -> bool {
        !self.enabled || self.install_progress.is_some()
    }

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

    fn upgrade_heading(&self, cx: &Context<'_, Self>) -> Div {
        let mode = if self.manual {
            "instances.create.browse"
        } else {
            "instances.create.manual"
        };
        let action = library::button("upgrade-version-mode", Tone::Plain, cx)
            .debug_selector(|| "upgrade-version-mode".into())
            .icon(if self.manual {
                DesignIcon::List
            } else {
                DesignIcon::Pencil
            })
            .label(tr(cx, mode))
            .small()
            .on_click(cx.listener(|form, _, window, cx| form.toggle_manual_versions(window, cx)));
        h_flex()
            .w_full()
            .justify_between()
            .child(
                Label::new(tr(cx, "upgrade.target"))
                    .text_sm()
                    .font_weight(axlauncher_ui::FontWeight::SEMIBOLD),
            )
            .child(action)
    }

    fn upgrade_fields(&self, cx: &mut Context<'_, Self>) -> Div {
        let title = self.upgrade_heading(cx);
        let loader = compact_select(&self.loader, false, cx)
            .id("upgrade-loader")
            .accessibility_label(tr(cx, "instances.create.loader"))
            .w_full();
        let fields = h_flex()
            .w_full()
            .gap_3()
            .items_end()
            .child(
                field(
                    "upgrade-minecraft-label",
                    tr(cx, "instances.create.minecraft.label"),
                    self.minecraft_input(false, cx),
                )
                .flex_1()
                .min_w_0(),
            )
            .child(
                field(
                    "upgrade-loader-label",
                    tr(cx, "instances.create.loader"),
                    loader,
                )
                .flex_1()
                .min_w_0(),
            );
        v_flex()
            .debug_selector(|| "upgrade-profile-form".into())
            .flex_shrink_0()
            .gap_3()
            .w_full()
            .p_4()
            .rounded(px(15.))
            .bg(library::surface(cx))
            .child(title)
            .child(fields)
            .when(self.loader_kind(cx).is_some(), |v| {
                v.child(
                    field(
                        "upgrade-build-label",
                        tr(cx, "instances.create.loader.version"),
                        self.build_input(false, cx),
                    )
                    .w_full(),
                )
            })
            .when(!self.manual, |v| v.child(self.catalog_feedback(cx)))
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

    fn catalog_feedback(&self, cx: &mut Context<'_, Self>) -> AnyElement {
        let mut feedback = v_flex().gap_1();
        if let Some(status) = Self::minecraft_feedback(&self.minecraft_status, cx) {
            feedback = feedback.child(status);
        }
        if let Some(status) = Self::loader_feedback(&self.loader_catalog, cx) {
            feedback = feedback.child(status);
        }
        feedback.into_any_element()
    }

    fn minecraft_feedback(
        status: &CatalogStatus,
        cx: &mut Context<'_, Self>,
    ) -> Option<AnyElement> {
        match status {
            CatalogStatus::Loading => Some(
                Label::new(tr(cx, "instances.create.status.loading"))
                    .text_sm()
                    .into_any_element(),
            ),
            CatalogStatus::Empty => Some(
                Label::new(tr(cx, "instances.create.minecraft.empty"))
                    .text_sm()
                    .into_any_element(),
            ),
            CatalogStatus::Failed(error) => Some(retry_row(
                "minecraft-versions-error",
                interpolate(tr(cx, "upgrade.minecraft-error"), &[("error", error)]),
                Button::new("minecraft-versions-retry")
                    .label(tr(cx, "instances.create.minecraft.retry"))
                    .on_click(
                        cx.listener(|view, _, window, cx| view.load_minecraft_versions(window, cx)),
                    ),
                cx,
            )),
            _ => None,
        }
    }

    pub(super) fn loader_feedback(
        catalog: &LoaderCatalog,
        cx: &mut Context<'_, Self>,
    ) -> Option<AnyElement> {
        match catalog.notice() {
            Some(LoaderNotice::Empty) => Some(
                Label::new(tr(cx, "instances.create.loader.empty"))
                    .text_sm()
                    .into_any_element(),
            ),
            Some(LoaderNotice::Failed(error)) => Some(retry_row(
                "loader-versions-error",
                interpolate(tr(cx, "upgrade.loader-error"), &[("error", error)]),
                Button::new("loader-versions-retry")
                    .label(tr(cx, "instances.create.loader.retry"))
                    .on_click(
                        cx.listener(|view, _, window, cx| view.load_loader_versions(window, cx)),
                    ),
                cx,
            )),
            _ => None,
        }
    }
}

impl ProfileCreation {
    fn minecraft_input(&self, disabled: bool, cx: &App) -> AnyElement {
        if self.manual {
            return axlauncher_ui::div()
                .debug_selector(|| "manual-game-version".into())
                .w_full()
                .child(
                    text_input(&self.manual_game, disabled, cx)
                        .id("new-profile-minecraft-manual")
                        .aria_label(tr(cx, "instances.create.minecraft.label")),
                )
                .into_any_element();
        }
        compact_select(&self.minecraft, disabled, cx)
            .accessibility_label(tr(cx, "instances.create.minecraft.label"))
            .placeholder(
                self.minecraft_status
                    .placeholder(cx, tr(cx, "instances.create.minecraft.choose")),
            )
            .search_placeholder(tr(cx, "instances.create.minecraft.search"))
            .menu_width(rems(20.))
            .disabled(disabled || !matches!(self.minecraft_status, CatalogStatus::Ready))
            .into_any_element()
    }

    pub(super) fn build_input(&self, disabled: bool, cx: &App) -> AnyElement {
        if self.manual {
            return text_input(&self.manual_build, disabled, cx)
                .id("new-profile-loader-manual")
                .aria_label(tr(cx, "instances.create.loader.version"))
                .disabled(disabled)
                .into_any_element();
        }
        compact_select(&self.loader_version, disabled, cx)
            .accessibility_label(tr(cx, "instances.create.loader.version"))
            .placeholder(self.loader_catalog.placeholder(cx))
            .search_placeholder(tr(cx, "instances.create.loader.search"))
            .menu_width(rems(17.))
            .disabled(disabled || !self.loader_catalog.is_ready())
            .into_any_element()
    }
}

pub(super) fn field(label_id: &'static str, label: &'static str, control: impl IntoElement) -> Div {
    v_flex()
        .gap_1()
        .child(Label::new(label).id(label_id).text_sm())
        .child(control)
}

fn retry_row(label_id: &'static str, message: String, button: Button, cx: &App) -> AnyElement {
    h_flex()
        .gap_2()
        .items_center()
        .flex_wrap()
        .child(
            Label::new(message)
                .id(label_id)
                .text_sm()
                .text_color(cx.theme().danger),
        )
        .child(button)
        .into_any_element()
}
