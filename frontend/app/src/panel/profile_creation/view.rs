// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, AnyElement, App, Button, CheckboxState, ClickEvent, Context, Div, IntoElement,
    Label, SharedString, Sizable, Window, h_flex, rems, v_flex,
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

pub(super) fn checkbox_listener(
    cx: &Context<'_, ProfileCreation>,
    apply: impl Fn(&mut ProfileCreation, bool) + 'static,
) -> impl Fn(CheckboxState, &ClickEvent, &mut Window, &mut App) + 'static {
    let listener = cx.listener(move |form, state: &CheckboxState, _, cx| {
        apply(form, *state == CheckboxState::Checked);
        cx.notify();
    });
    move |state, _, window, cx| listener(&state, window, cx)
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

impl ProfileCreation {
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

    pub(super) fn upgrade_fields(&self, cx: &mut Context<'_, Self>) -> Div {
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

    pub(super) fn minecraft_feedback(
        status: &CatalogStatus,
        cx: &mut Context<'_, Self>,
    ) -> Option<AnyElement> {
        let message = match status {
            CatalogStatus::Loading => {
                return Some(
                    Label::new(tr(cx, "instances.create.status.loading"))
                        .text_sm()
                        .into_any_element(),
                );
            }
            CatalogStatus::Empty => tr(cx, "instances.create.minecraft.empty").to_owned(),
            CatalogStatus::Failed(error) => {
                interpolate(tr(cx, "upgrade.minecraft-error"), &[("error", error)])
            }
            CatalogStatus::Idle | CatalogStatus::Ready => return None,
        };
        Some(retry_row(
            "minecraft-versions-error",
            message,
            Button::new("minecraft-versions-retry")
                .label(tr(cx, "instances.create.minecraft.retry"))
                .on_click(
                    cx.listener(|view, _, window, cx| view.load_minecraft_versions(window, cx)),
                ),
            cx,
        ))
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
    pub(super) fn minecraft_input(&self, disabled: bool, cx: &App) -> AnyElement {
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
