// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, AnyElement, App, Button, ButtonVariants, Context, Disableable, Div, Input,
    IntoElement, Label, PageLayout, Render, SharedString, Sizable, Window, h_flex, rems, v_flex,
};

use crate::i18n::{interpolate, tr};
use axlauncher_ui::{
    DesignIcon, compact_select,
    library::{self, Tone},
    px, text_input,
};

use super::{BrowseCreationDirectory, CatalogStatus, LoaderCatalog, ProfileCreation};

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
        let disabled = !self.enabled || self.install_progress.is_some();
        if self.upgrading {
            return self.upgrade_fields(cx).into_any_element();
        }
        let versions = v_flex()
            .gap_3()
            .min_w_0()
            .child(
                field(
                    "profile-minecraft-label",
                    tr(cx, "instances.create.minecraft.label"),
                    self.minecraft_input(disabled, cx),
                )
                .w_full(),
            )
            .when(!self.manual, |column| {
                column.children(Self::minecraft_feedback(&self.minecraft_status, cx))
            })
            .child(self.version_mode_button(disabled, cx));
        let configuration = self.creation_fields(disabled, cx);
        let width = PageLayout::new(window).content_width();
        let layout = if width < px(720.) {
            v_flex()
                .gap_5()
                .child(versions.w_full())
                .child(configuration.w_full())
        } else {
            h_flex()
                .items_start()
                .gap_6()
                .child(
                    versions
                        .w((width * 0.35).min(px(380.)))
                        .flex_shrink_0()
                        .pr_6()
                        .border_r_1()
                        .border_color(cx.theme().border),
                )
                .child(configuration.flex_1().min_w_0())
        };
        layout.id("create-profile-form").w_full().into_any_element()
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

    fn creation_fields(&self, disabled: bool, cx: &mut Context<'_, Self>) -> Div {
        let has_loader = self.loader_kind(cx).is_some();
        let name_label = tr(cx, "instances.create.name");
        let name = Input::new(&self.name)
            .id("new-profile-name")
            .aria_label(name_label)
            .disabled(disabled);
        let loader = compact_select(&self.loader, disabled, cx)
            .placeholder(tr(cx, "instances.create.loader.choose"))
            .accessibility_label(tr(cx, "instances.create.loader"))
            .disabled(disabled);
        v_flex()
            .gap_4()
            .child(field("profile-name-label", name_label, name).w_full())
            .child(self.destination_field(disabled, cx).w_full())
            .child(
                field(
                    "profile-loader-label",
                    tr(cx, "instances.create.loader"),
                    loader,
                )
                .w_full(),
            )
            .when(has_loader, |column| {
                column.child(
                    field(
                        "profile-loader-version-label",
                        tr(cx, "instances.create.loader.version"),
                        self.build_input(disabled, cx),
                    )
                    .w_full(),
                )
            })
            .when(!self.manual, |column| {
                column.children(Self::loader_feedback(&self.loader_catalog, cx))
            })
            .children(self.install_progress.map(|progress| {
                Label::new(crate::installation_progress::state_message(progress, cx))
                    .id("new-instance-progress")
                    .text_sm()
            }))
            .child(h_flex().justify_end().child(self.submit_button(disabled, cx)))
    }

    fn destination_field(&self, disabled: bool, cx: &Context<'_, Self>) -> Div {
        let picking = self.directory_editing;
        let browse = Button::new("new-profile-browse-directory")
            .small()
            .label(tr(cx, "settings.minecraft-roots.add"))
            .disabled(disabled || picking)
            .on_click(cx.listener(|_, _, _, cx| cx.emit(BrowseCreationDirectory)));
        field(
            "profile-destination-label",
            tr(cx, "instances.create.destination"),
            h_flex()
                .gap_2()
                .w_full()
                .child(v_flex().flex_1().min_w_0().child(self.destination.render(
                    "new-profile-destination",
                    disabled || picking,
                    cx,
                )))
                .child(browse),
        )
    }

    fn submit_button(&self, disabled: bool, cx: &mut Context<'_, Self>) -> Button {
        let label = "instances.create.submit";
        Button::new("new-profile-create")
            .label(tr(cx, label))
            .primary()
            .disabled(disabled || self.directory_editing || self.profile(cx).is_none())
            .on_click(cx.listener(|form, _, _, cx| form.submit(cx)))
    }

    fn version_mode_button(&self, disabled: bool, cx: &mut Context<'_, Self>) -> Button {
        let label = if self.manual {
            tr(cx, "instances.create.browse")
        } else {
            tr(cx, "instances.create.manual")
        };
        Button::new("new-profile-version-mode")
            .self_start()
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

    fn loader_feedback(catalog: &LoaderCatalog, cx: &mut Context<'_, Self>) -> Option<AnyElement> {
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

    fn build_input(&self, disabled: bool, cx: &App) -> AnyElement {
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

fn field(label_id: &'static str, label: &'static str, control: impl IntoElement) -> Div {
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
