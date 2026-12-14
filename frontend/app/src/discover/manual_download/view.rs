// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! The download dialog's body: choose an instance, or pick a game version
//! and loader and save the release with its dependencies.

use std::rc::Rc;

use axlauncher_core::desktop::content_catalog::{
    DependencyRelease, ProjectKind, ResolvedDependency, SaveOutcome,
};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, Anchor, AnyElement, App, Button, Context, DesignIcon, Disableable, ElementId,
    Icon, IntoElement, Render, Window, captioned_rule, checkout_card, choice_trigger, div,
    drawer_release, file_action, h_flex, primary_button, quiet_dropdown, secondary_button, v_flex,
};

use super::super::project_icon::icon_image;
use super::super::view::release_card_parts;
use super::menus::{
    Choose, choices_menu, choose_instance, manage_instances, option_menu, release_placeholder,
};
use super::{Dependencies, ManualDownload, SaveState, primary_file};
use crate::byte_size::byte_size;
use crate::i18n::{interpolate, tr};

impl Render for ManualDownload {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        v_flex()
            .w_full()
            .gap_4()
            .child(captioned_rule(
                tr(cx, "discover.download-dialog.install"),
                cx,
            ))
            .child(self.target(cx))
            .child(muted(tr(cx, "discover.download-dialog.install-hint"), cx))
            .child(captioned_rule(
                tr(cx, "discover.download-dialog.manual"),
                cx,
            ))
            .child(self.choices(cx))
            .child(self.release_section(cx))
            .children(self.dependency_section(window, cx))
            .child(self.footer(cx))
    }
}

impl ManualDownload {
    /// The instance choice; choosing adds the project to that instance's
    /// pending list and closes the dialog.
    fn target(&self, cx: &Context<'_, Self>) -> AnyElement {
        let trigger = choice_trigger(
            "discover-download-target",
            Icon::new(DesignIcon::Boxes).text_color(cx.theme().primary),
            tr(cx, "discover.target.choose"),
            cx,
        );
        let (discover, project) = (self.discover.clone(), self.project.clone());
        let choose: Rc<Choose> = Rc::new(move |index, window, cx| {
            choose_instance(&discover, &project, index, window, cx)
        });
        let manager = self.discover.clone();
        let manage: Rc<dyn Fn(&mut Window, &mut App)> =
            Rc::new(move |window, cx| manage_instances(&manager, window, cx));
        let discover = self.discover.clone();
        let mod_kind = self.project.kinds.contains(&ProjectKind::Mod);
        quiet_dropdown(trigger, Anchor::TopLeft, false, move |menu, _, cx| {
            let choices = discover
                .upgrade()
                .map(|view| view.read(cx).instance_choice_rows())
                .unwrap_or_default();
            choices_menu(menu, &choices, mod_kind, &choose, &manage, cx)
        })
    }

    /// The game version and loader, side by side.
    fn choices(&self, cx: &Context<'_, Self>) -> AnyElement {
        if self.versions.is_empty() {
            let note = match &self.error {
                Some(error) => error.clone(),
                None => tr(cx, "discover.download-dialog.loading-versions").to_owned(),
            };
            return muted(note, cx).into_any_element();
        }
        let game = self.game.clone().unwrap_or_default();
        let loader = self.loader.as_deref().map_or_else(String::new, |loader| {
            super::super::instance::loader_label(loader).to_owned()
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
            )))
            .child(div().flex_1().min_w_0().child(option_menu(
                choice_trigger("discover-download-loader", DesignIcon::Layers2, loader, cx),
                self.loaders(),
                self.loader.clone(),
                Rc::new(pick_loader),
                true,
            )))
            .into_any_element()
    }

    fn release_section(&self, cx: &mut Context<'_, Self>) -> AnyElement {
        let Some(release) = self.release().cloned() else {
            return self.missing_release(cx);
        };
        let (name, badge, facts) = release_card_parts(&release, cx);
        let save = primary_file(&release).map(|file| {
            let label = interpolate(
                tr(cx, "discover.download-dialog.save-file"),
                &[("name", file.name())],
            );
            file_action("discover-download-release", label, cx)
                .disabled(self.busy() || self.paths.is_none())
                .on_click(cx.listener(move |view, _, _, cx| view.save_one(file.clone(), cx)))
        });
        drawer_release(name, badge, facts, cx)
            .children(save)
            .into_any_element()
    }

    /// A placeholder while versions load, otherwise why there is no release.
    fn missing_release(&self, cx: &App) -> AnyElement {
        if self.loading.is_some() {
            return release_placeholder();
        }
        muted(tr(cx, "discover.download-dialog.no-release"), cx).into_any_element()
    }

    fn dependency_section(
        &self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Option<AnyElement> {
        let body = match &self.dependencies {
            Dependencies::Idle => return None,
            Dependencies::Ready(resolved) if resolved.is_empty() => return None,
            Dependencies::Loading => {
                muted(tr(cx, "discover.download-dialog.checking-dependencies"), cx)
                    .into_any_element()
            }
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
        let id = ElementId::Name(
            format!("discover-dependency:{}", dependency.dependency.project_id).into(),
        );
        let icon = icon_image(dependency.icon_url.as_deref(), &self.images, window, cx);
        let (detail, size, file) = match &dependency.release {
            DependencyRelease::Compatible(version) => {
                let file = primary_file(version);
                let size = file.as_ref().map(|file| byte_size(file.size()));
                (version.number.clone(), size, file)
            }
            DependencyRelease::Unavailable => (
                tr(cx, "discover.download-dialog.dependency-unavailable").to_owned(),
                None,
                None,
            ),
            DependencyRelease::Failed(error) => (error.clone(), None, None),
        };
        let save = file.map(|file| {
            let label = interpolate(
                tr(cx, "discover.download-dialog.save-file"),
                &[("name", file.name())],
            );
            file_action(id.clone(), label, cx)
                .disabled(self.busy() || self.paths.is_none())
                .on_click(cx.listener(move |view, _, _, cx| view.save_one(file.clone(), cx)))
        });
        dependency_line(id, icon, dependency.name.clone(), detail, size, cx)
            .children(save)
            .into_any_element()
    }

    /// The file count with the bundle and separate-save actions.
    fn footer(&self, cx: &mut Context<'_, Self>) -> AnyElement {
        let files = self.files();
        let dependencies = files.len().saturating_sub(1);
        let disabled = files.is_empty() || self.busy() || self.paths.is_none();
        let summary = if dependencies == 0 {
            tr(cx, "discover.download-dialog.single").to_owned()
        } else {
            interpolate(
                tr(cx, "discover.download-dialog.includes"),
                &[("count", &dependencies.to_string())],
            )
        };
        let actions = if dependencies == 0 {
            vec![self.save_button(files.into_iter().next(), disabled, cx)]
        } else {
            vec![
                secondary_button("discover-download-zip", disabled, cx)
                    .icon(DesignIcon::FileBox)
                    .label(tr(cx, "discover.download-dialog.zip"))
                    .on_click(cx.listener(|view, _, _, cx| view.save_all(true, cx))),
                primary_button("discover-download-folder", disabled, cx)
                    .icon(DesignIcon::FolderOpen)
                    .label(tr(cx, "discover.download-dialog.save-all"))
                    .on_click(cx.listener(|view, _, _, cx| view.save_all(false, cx))),
            ]
        };
        v_flex()
            .gap_3()
            .pt_4()
            .border_t_1()
            .border_color(cx.theme().border)
            .children(self.save_status(cx))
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
    fn save_button(
        &self,
        file: Option<axlauncher_core::desktop::content_catalog::VersionFile>,
        disabled: bool,
        cx: &mut Context<'_, Self>,
    ) -> Button {
        let button = primary_button("discover-download-save", disabled, cx)
            .icon(DesignIcon::Download)
            .label(tr(cx, "discover.download-dialog.save"));
        let Some(file) = file else {
            return button;
        };
        button.on_click(cx.listener(move |view, _, _, cx| view.save_one(file.clone(), cx)))
    }

    fn save_status(&self, cx: &App) -> Option<AnyElement> {
        let text = match &self.save {
            SaveState::Idle | SaveState::Choosing => return None,
            SaveState::Saving => tr(cx, "discover.download-dialog.saving").to_owned(),
            SaveState::SavedFile(path) => interpolate(
                tr(cx, "discover.saved-file"),
                &[("path", &path.to_string_lossy())],
            ),
            SaveState::Failed(error) => {
                interpolate(tr(cx, "discover.download-failed"), &[("error", error)])
            }
            SaveState::Saved(report) => report_text(report, cx),
        };
        Some(muted(text, cx).into_any_element())
    }
}

/// What a multi-file save did, naming any file that failed.
fn report_text(report: &axlauncher_core::desktop::content_catalog::SaveReport, cx: &App) -> String {
    let failed: Vec<_> = report
        .files
        .iter()
        .filter(|file| {
            matches!(
                file.outcome,
                SaveOutcome::Failed(_) | SaveOutcome::Cancelled
            )
        })
        .map(|file| file.name.as_str())
        .collect();
    if !failed.is_empty() {
        return interpolate(
            tr(cx, "discover.download-dialog.partial"),
            &[
                ("count", &failed.len().to_string()),
                ("names", &failed.join(tr(cx, "discover.list-separator"))),
            ],
        );
    }
    match &report.archive {
        Some(path) => interpolate(
            tr(cx, "discover.saved-file"),
            &[("path", &path.to_string_lossy())],
        ),
        None => interpolate(
            tr(cx, "discover.download-dialog.saved"),
            &[("count", &report.files.len().to_string())],
        ),
    }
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
