// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Select a game version and loader and save a release with its dependencies.

use std::rc::Rc;

use axlauncher_core::desktop::content_catalog::{DependencyRelease, ResolvedDependency};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, AnyElement, App, Button, Context, DesignIcon, Disableable, ElementId, IntoElement,
    Render, Window, captioned_rule, checkout_card, choice_trigger, div, drawer_release,
    file_action, h_flex, motion, primary_button, px, secondary_button, skeleton_block,
    skeleton_group, skeleton_line, v_flex,
};

use super::menus::{option_menu, release_placeholder};
use super::{Dependencies, ManualDownload};
use crate::byte_size::byte_size;
use crate::discover::project_icon::icon_image;
use crate::discover::project_labels::release_card_parts;
use crate::i18n::{interpolate, tr};

impl Render for ManualDownload {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        v_flex()
            .w_full()
            .gap_4()
            .child(captioned_rule(
                tr(cx, "discover.download-dialog.manual"),
                cx,
            ))
            .when(
                !self.versions.is_empty() || self.loading.is_some(),
                |body| body.child(self.choices(cx)),
            )
            .child(motion::loading_swap(
                "download-release",
                self.release_section(cx),
                window,
                cx,
                |_| release_placeholder(),
            ))
            .children(self.dependency_section(window, cx))
            .child(self.footer(cx))
    }
}

impl ManualDownload {
    /// The game version and loader, side by side.
    fn choices(&self, cx: &Context<'_, Self>) -> AnyElement {
        if self.versions.is_empty() {
            return choice_placeholder(cx);
        }
        let game = self.game.clone().unwrap_or_default();
        let loader = self.loader.as_deref().map_or_else(String::new, |loader| {
            crate::discover::instance::loader_label(loader).to_owned()
        });
        let pick_game =
            cx.listener(|view, game: &String, _, cx| view.choose_game(game.clone(), cx));
        let pick_loader =
            cx.listener(|view, loader: &String, _, cx| view.choose_loader(loader.clone(), cx));
        h_flex()
            .w_full()
            .gap_3()
            .child(div().flex_1().min_w_0().child(option_menu(
                choice_trigger("discover-download-game", DesignIcon::Box, game.clone(), cx),
                self.game_versions(),
                Some(game),
                Rc::new(pick_game),
                false,
                self.busy(),
            )))
            .child(div().flex_1().min_w_0().child(option_menu(
                choice_trigger("discover-download-loader", DesignIcon::Layers2, loader, cx),
                self.loaders(),
                self.loader.clone(),
                Rc::new(pick_loader),
                true,
                self.busy(),
            )))
            .into_any_element()
    }

    fn release_section(&self, cx: &mut Context<'_, Self>) -> Option<AnyElement> {
        let Some(release) = self.release().cloned() else {
            let empty = self
                .error
                .as_deref()
                .unwrap_or_else(|| tr(cx, "discover.download-dialog.no-release"));
            return self
                .loading
                .is_none()
                .then(|| muted(empty.to_owned(), cx).into_any_element());
        };
        let (name, badge, facts) = release_card_parts(&release, cx);
        let save = release.primary_download().cloned().map(|file| {
            let label = interpolate(
                tr(cx, "discover.download-dialog.save-file"),
                &[("name", file.name())],
            );
            file_action("discover-download-release", label, cx)
                .disabled(!self.can_save())
                .on_click(
                    cx.listener(move |view, _, window, cx| view.save_one(file.clone(), window, cx)),
                )
        });
        Some(
            drawer_release(name, badge, facts, cx)
                .when(save.is_none(), |row| {
                    row.child(muted(tr(cx, "discover.download-unavailable"), cx))
                })
                .children(save)
                .into_any_element(),
        )
    }

    fn dependency_section(
        &self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Option<AnyElement> {
        let body = match &self.dependencies {
            Dependencies::Idle => return None,
            Dependencies::Ready(resolved) if resolved.is_empty() => return None,
            Dependencies::Loading { .. } => dependency_placeholder(cx),
            Dependencies::Failed(error) => muted(
                interpolate(
                    tr(cx, "discover.download-dialog.dependency-failed"),
                    &[("error", error)],
                ),
                cx,
            )
            .into_any_element(),
            Dependencies::Ready(resolved) => {
                let rows: Vec<_> = resolved
                    .iter()
                    .map(|dependency| self.dependency_row(dependency, window, cx))
                    .collect();
                checkout_card(cx).children(rows).into_any_element()
            }
        };
        Some(
            v_flex()
                .gap_3()
                .child(
                    div()
                        .font_weight(axlauncher_ui::FontWeight::BOLD)
                        .text_color(cx.theme().foreground)
                        .child(tr(cx, "discover.download-dialog.dependencies")),
                )
                .child(body)
                .into_any_element(),
        )
    }

    fn dependency_row(
        &self,
        dependency: &ResolvedDependency,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let id = ElementId::Name(format!("discover-dependency:{}", dependency.key()).into());
        let icon = icon_image(dependency.icon_url.as_deref(), &self.images, window, cx);
        let file = dependency.primary_download().cloned();
        let size = file.as_ref().map(|file| byte_size(file.size()));
        let detail = match &dependency.release {
            DependencyRelease::Compatible(version) if file.is_some() => version.number.clone(),
            DependencyRelease::Compatible(_) => tr(cx, "discover.download-unavailable").to_owned(),
            DependencyRelease::Unavailable => {
                tr(cx, "discover.download-dialog.dependency-unavailable").to_owned()
            }
            DependencyRelease::Failed(error) => error.clone(),
        };
        let save = file.map(|file| {
            let label = interpolate(
                tr(cx, "discover.download-dialog.save-file"),
                &[("name", file.name())],
            );
            file_action(id.clone(), label, cx)
                .disabled(!self.can_save())
                .on_click(
                    cx.listener(move |view, _, window, cx| view.save_one(file.clone(), window, cx)),
                )
        });
        dependency_line(id, icon, dependency.name.clone(), detail, size, cx)
            .children(save)
            .into_any_element()
    }

    /// The file count with the bundle and separate-save actions.
    fn footer(&self, cx: &mut Context<'_, Self>) -> AnyElement {
        let files = self.files();
        let dependencies = self.dependencies.resolved().map_or(0, <[_]>::len);
        let disabled = files.is_none() || !self.can_save();
        let summary = match &files {
            None => String::new(),
            Some(_) if dependencies == 0 => tr(cx, "discover.download-dialog.single").to_owned(),
            Some(_) => interpolate(
                tr(cx, "discover.download-dialog.includes"),
                &[("count", &dependencies.to_string())],
            ),
        };
        let actions = if dependencies == 0 {
            vec![Self::save_button(disabled, cx)]
        } else {
            vec![
                secondary_button("discover-download-zip", disabled, cx)
                    .icon(DesignIcon::FileBox)
                    .label(tr(cx, "discover.download-dialog.zip"))
                    .on_click(cx.listener(|view, _, window, cx| view.save_all(true, window, cx))),
                primary_button("discover-download-folder", disabled, cx)
                    .icon(DesignIcon::FolderOpen)
                    .label(tr(cx, "discover.download-dialog.save-all"))
                    .on_click(cx.listener(|view, _, window, cx| view.save_all(false, window, cx))),
            ]
        };
        v_flex()
            .gap_3()
            .pt_4()
            .border_t_1()
            .border_color(cx.theme().border)
            .child(
                h_flex()
                    .w_full()
                    .justify_between()
                    .gap_3()
                    .child(muted(summary, cx))
                    .child(h_flex().gap_3().children(actions)),
            )
            .into_any_element()
    }

    /// "Save as" for a release without dependencies.
    fn save_button(disabled: bool, cx: &mut Context<'_, Self>) -> Button {
        let button = primary_button("discover-download-save", disabled, cx)
            .icon(DesignIcon::Download)
            .label(tr(cx, "discover.download-dialog.save"));
        button.on_click(cx.listener(|view, _, window, cx| view.save_single_release(window, cx)))
    }
}

fn choice_placeholder(cx: &App) -> AnyElement {
    let fields = ["game", "loader"].map(|id| {
        div()
            .id(id)
            .flex_1()
            .min_w_0()
            .child(skeleton_block(cx).h(px(44.)).rounded_xl())
    });
    skeleton_group(
        "download-choices-loading",
        tr(cx, "discover.download-dialog.loading-versions"),
    )
    .flex_row()
    .w_full()
    .gap_3()
    .children(fields)
    .into_any_element()
}

fn dependency_placeholder(cx: &App) -> AnyElement {
    let rows = [0.72, 0.53].into_iter().enumerate().map(|(slot, width)| {
        h_flex()
            .id(("download-dependency", slot))
            .px_4()
            .py_2()
            .gap_3()
            .child(skeleton_block(cx).size_7().flex_none())
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(skeleton_line("name", width, cx)),
            )
            .child(
                div()
                    .id("save")
                    .size_7()
                    .child(skeleton_block(cx).size_full()),
            )
    });
    skeleton_group(
        "download-dependencies-loading",
        tr(cx, "discover.download-dialog.checking-dependencies"),
    )
    .child(checkout_card(cx).children(rows))
    .into_any_element()
}

fn dependency_line(
    id: ElementId,
    icon: AnyElement,
    name: String,
    detail: String,
    size: Option<String>,
    cx: &App,
) -> axlauncher_ui::Stateful<axlauncher_ui::Div> {
    h_flex()
        .id(id)
        .w_full()
        .px_4()
        .py_2()
        .gap_3()
        .border_b_1()
        .border_color(cx.theme().border)
        .child(
            h_flex()
                .size_7()
                .flex_shrink_0()
                .items_center()
                .justify_center()
                .overflow_hidden()
                .rounded_md()
                .child(icon),
        )
        .child(
            div()
                .flex_shrink_0()
                .font_weight(axlauncher_ui::FontWeight::SEMIBOLD)
                .text_color(cx.theme().foreground)
                .child(name),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child(detail),
        )
        .children(size.map(|size| {
            div()
                .flex_shrink_0()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child(size)
        }))
}

#[track_caller]
fn muted(text: impl Into<axlauncher_ui::SharedString>, cx: &App) -> axlauncher_ui::Label {
    axlauncher_ui::Label::new(text)
        .text_sm()
        .text_color(cx.theme().muted_foreground)
}

#[cfg(all(test, debug_assertions))]
#[path = "../../../../../../tests/frontend/app/src/discover/view/manual_download/view.rs"]
mod tests;
