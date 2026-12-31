// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::{
    BrowseCreationDirectory, Choice, ProfileCreation, ProfileRequested, choices::loader_options,
    nonempty, versions::meadow, view::field,
};
use crate::i18n::{interpolate, language, tr};
use axlauncher_core::desktop::{
    data::GameSelection,
    installation::CreationArtwork,
    instances::{is_version_id, is_visible_instance_name},
    launching::LoaderKind,
};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, AnyElement, App, Button, Context, DesignIcon, Disableable, Div, ElementId,
    FontWeight, Icon, Image, ImageFormat, IntoElement, Label, LoaderMark, NotificationType,
    ObjectFit, Pixels, SelectItem, SharedString, Sizable, Window, WindowExt, div, h_flex, img,
    library::{self, Tone},
    loader_mark, px, quiet_toast, text_input, v_flex,
};
use std::sync::{Arc, LazyLock};

static VALLEY: LazyLock<Arc<Image>> = LazyLock::new(|| {
    Arc::new(Image::from_bytes(
        ImageFormat::Svg,
        include_bytes!("../../../assets/creation/valley.svg").to_vec(),
    ))
});

fn loader_icon(id: &str, size: Pixels, cx: &App) -> AnyElement {
    if id == GameSelection::VANILLA_KIND {
        return meadow(size);
    }
    if let Some(mark) = LoaderMark::for_kind(id) {
        return loader_mark(mark, size, cx).into_any_element();
    }
    Icon::new(DesignIcon::Layers)
        .size(size)
        .text_color(cx.theme().primary)
        .into_any_element()
}

impl ProfileCreation {
    pub(super) fn name_error(&self, cx: &App) -> Option<&'static str> {
        let input = self.name.read(cx).value();
        let name = nonempty(&input)?;
        if !is_visible_instance_name(name) {
            return Some("instances.create.name.invalid");
        }
        if self.destination.selected(cx).is_some() && !is_version_id(name) {
            return Some("instances.create.name.folder");
        }
        None
    }

    pub(super) fn minecraft_value(&self, cx: &App) -> Option<SharedString> {
        if self.manual {
            Some(self.manual_game.read(cx).value())
        } else {
            self.minecraft.read(cx).selected_value().cloned()
        }
    }

    fn version_label(&self, cx: &App) -> String {
        self.minecraft_value(cx)
            .filter(|id| !id.trim().is_empty())
            .map(|id| format!("Minecraft {}", id.trim()))
            .unwrap_or_else(|| tr(cx, "instances.create.minecraft.choose").to_owned())
    }

    fn loader_build(&self, cx: &App) -> Option<SharedString> {
        if self.manual {
            Some(self.manual_build.read(cx).value())
        } else {
            self.loader_version.read(cx).selected_value().cloned()
        }
    }

    fn summary(&self, compact: bool, cx: &App) -> Div {
        let input = self.name.read(cx).value();
        let name = nonempty(&input)
            .unwrap_or_else(|| tr(cx, "library.new"))
            .to_owned();
        let selected = self.loader.read(cx).selected_value();
        let loader = loader_options(language(cx))
            .find(|option| Some(option.value()) == selected)
            .map(|option| option.title())
            .unwrap_or_default();
        let loader = match self.loader_build(cx) {
            Some(build) if self.loader_kind(cx).is_some() && !build.trim().is_empty() => {
                format!("{loader} {}", build.trim()).into()
            }
            _ => loader,
        };
        let radius = px(14.);
        let height = if compact { px(68.) } else { px(104.) };
        let description = v_flex()
            .absolute()
            .inset_0()
            .justify_center()
            .px_4()
            .gap_1()
            .text_color(library::banner_text())
            .child(
                div()
                    .text_lg()
                    .font_weight(FontWeight::BOLD)
                    .truncate()
                    .child(name),
            )
            .child(div().text_sm().truncate().child(loader));
        div()
            .debug_selector(|| "creation-summary".into())
            .relative()
            .w_full()
            .flex_shrink_0()
            .h(height)
            .rounded(radius)
            .bg(cx.theme().primary)
            .child(
                img(VALLEY.clone())
                    .absolute()
                    .inset_0()
                    .w_full()
                    .h(height)
                    .max_h(height)
                    .max_w_full()
                    .object_fit(ObjectFit::Cover)
                    .rounded(radius),
            )
            .child(library::banner_shade().rounded(radius))
            .child(description)
    }

    fn profile(&self, cx: &App) -> Option<(String, GameSelection)> {
        if self.name_error(cx).is_some() {
            return None;
        }
        let name = self.name.read(cx).value();
        Some((nonempty(&name)?.to_owned(), self.game_selection(cx)?))
    }

    pub(in crate::panel) fn game_selection(&self, cx: &App) -> Option<GameSelection> {
        let minecraft = self.minecraft_value(cx)?;
        let game = GameSelection::new(nonempty(&minecraft)?);
        let Some(kind) = self.loader_kind(cx) else {
            return Some(game);
        };
        let build = self.loader_build(cx)?;
        let game = game.with_loader(kind.as_str(), nonempty(&build).map(str::to_owned));
        Some(self.with_adjuncts(game, cx))
    }

    fn creation_artwork(&self, cx: &App) -> CreationArtwork {
        if self.destination.selected(cx).is_some() {
            return CreationArtwork::default();
        }
        self.artwork.selection()
    }

    fn with_adjuncts(&self, mut game: GameSelection, cx: &App) -> GameSelection {
        if self.upgrading {
            return game;
        }
        for kind in self.adjuncts.selected() {
            game = self.with_adjunct(game, *kind, cx);
        }
        game
    }

    fn with_adjunct(&self, game: GameSelection, kind: LoaderKind, cx: &App) -> GameSelection {
        if self.adjunct_enabled(kind, cx) {
            return game.with_adjunct(kind.as_str(), None);
        }
        game
    }

    fn submit(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if self.disabled() || self.directory_editing {
            return;
        }
        let Some((name, game)) = self.profile(cx) else {
            return;
        };
        cx.emit(ProfileRequested {
            name: name.clone(),
            game,
            root: self.destination.selected(cx),
            artwork: self.creation_artwork(cx),
            companions: self.companions(cx),
        });
        window.push_notification(
            quiet_toast(
                NotificationType::Info,
                interpolate(tr(cx, "instances.create.started"), &[("name", &name)]),
                cx,
            ),
            cx,
        );
        self.pending_names.push(name);
        self.name_edited = false;
        self.refresh_auto_name(window, cx);
        cx.notify();
    }

    pub(super) fn creation_fields(
        &self,
        disabled: bool,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Div {
        let has_loader = self.loader_kind(cx).is_some();
        let name_label = tr(cx, "instances.create.name");
        let name = text_input(&self.name, disabled, cx)
            .id("new-profile-name")
            .aria_label(name_label);
        let compact = window.viewport_size().height < px(700.);
        let loader = self.loader_buttons(disabled, compact, cx);
        v_flex()
            .gap(if compact { px(10.) } else { px(16.) })
            .child(self.summary(compact, cx))
            .child(
                field("profile-name-label", name_label, name)
                    .w_full()
                    .children(self.name_error(cx).map(|key| {
                        Label::new(tr(cx, key))
                            .id("creation-name-error")
                            .text_sm()
                            .text_color(cx.theme().danger)
                    })),
            )
            .child(self.artwork_fields(disabled, cx).w_full())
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
            .children(self.fabric_api_field(disabled, window, cx))
            .children(self.adjunct_section(disabled, window, cx))
            .when(!self.manual, |column| {
                column.children(Self::loader_feedback(&self.loader_catalog, cx))
            })
    }

    fn loader_buttons(&self, disabled: bool, compact: bool, cx: &Context<'_, Self>) -> Div {
        let buttons = loader_options(language(cx))
            .map(|choice| self.loader_card(choice, disabled, compact, cx));
        div().grid().grid_cols(3).w_full().gap_2().children(buttons)
    }

    fn loader_card(
        &self,
        choice: Choice,
        disabled: bool,
        compact: bool,
        cx: &Context<'_, Self>,
    ) -> Button {
        let selected = self.loader.read(cx).selected_value();
        let id = choice.value().clone();
        let active = Some(&id) == selected;
        let key = format!("creation-loader-{id}");
        let tone = if active { Tone::Strong } else { Tone::Subtle };
        let icon = loader_icon(&id, if compact { px(20.) } else { px(26.) }, cx);
        let content = v_flex()
            .w_full()
            .min_w_0()
            .gap_1()
            .items_center()
            .child(icon)
            .child(
                div()
                    .max_w_full()
                    .truncate()
                    .text_sm()
                    .child(choice.title()),
            );
        library::button(ElementId::Name(key.clone().into()), tone, cx)
            .debug_selector(move || key)
            .accessibility_label(choice.title())
            .toggled(active)
            .w_full()
            .min_w_0()
            .px_1()
            .h(if compact { px(56.) } else { px(72.) })
            .relative()
            .child(content)
            .when(active, |card| {
                card.border_1().border_color(cx.theme().primary).child(
                    div().absolute().right_1().top_1().child(
                        Icon::new(DesignIcon::Check)
                            .size_4()
                            .text_color(cx.theme().primary),
                    ),
                )
            })
            .disabled(disabled)
            .on_click(cx.listener(move |form, _, window, cx| form.choose_loader(&id, window, cx)))
    }

    fn choose_loader(
        &mut self,
        id: &SharedString,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if self.loader.read(cx).selected_value() == Some(id) {
            return;
        }
        self.loader
            .update(cx, |picker, cx| picker.set_selected_value(id, window, cx));
        self.version_changed(window, cx);
    }

    pub(super) fn creation_footer(&self, disabled: bool, cx: &mut Context<'_, Self>) -> Div {
        let summary = self.version_label(cx);
        v_flex()
            .flex_shrink_0()
            .gap_2()
            .py_4()
            .border_t_1()
            .border_color(cx.theme().border)
            .child(
                h_flex()
                    .gap_3()
                    .child(div().flex_1().min_w_0().text_sm().truncate().child(summary))
                    .child(self.submit_button(disabled, cx)),
            )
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
        library::button("new-profile-create", Tone::Primary, cx)
            .debug_selector(|| "new-profile-create".into())
            .icon(DesignIcon::Plus)
            .label(tr(cx, label))
            .flex_shrink_0()
            .disabled(disabled || self.directory_editing || self.profile(cx).is_none())
            .on_click(cx.listener(|form, _, window, cx| form.submit(window, cx)))
    }
}
