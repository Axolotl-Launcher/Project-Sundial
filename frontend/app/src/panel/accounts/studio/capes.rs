// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Cape previews are independent of skin and armor choices.
use super::{AccountsPanel, model::Cape, texture, view};
use crate::i18n::tr;
use axlauncher_core::desktop::{
    accounts::AccountId,
    player_skin::{CapeTexture, SkinEdit, SkinRequest},
};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, App, Button, Context, DesignIcon, Disableable, Div, Icon, IntoElement,
    RenderImage, SurfaceLevels, Task, div, h_flex, img,
    library::{self, Tone},
    primary_button, px, skeleton_block, skeleton_group, skeleton_line,
};
use image::imageops;
use std::sync::Arc;

#[derive(Default)]
pub(super) struct Capes {
    loading: Option<Task<()>>,
    failed: bool,
    choices: Option<Vec<Choice>>,
    active: Option<usize>,
    selected: Option<usize>,
}

struct Choice {
    cape: CapeTexture,
    texture: Cape,
    thumbnail: Option<Arc<RenderImage>>,
}

impl Choice {
    fn thumbnail(atlas: &image::RgbaImage) -> Arc<RenderImage> {
        let face = imageops::crop_imm(atlas, 1, 1, 10, 16).to_image();
        texture::display(imageops::resize(&face, 80, 128, imageops::Nearest))
    }

    fn decode(mut cape: CapeTexture) -> Self {
        let pixels = cape.png.take().as_deref().and_then(texture::decode);
        let thumbnail = pixels.as_ref().map(Self::thumbnail);
        Self {
            cape,
            texture: pixels.map_or(Cape::Profile, |image| Cape::Worn(Arc::new(image))),
            thumbnail,
        }
    }
}

impl Capes {
    pub fn clear(&mut self, cx: &mut App) {
        let items = self.choices.take().into_iter().flatten();
        for image in items.filter_map(|item| item.thumbnail) {
            cx.drop_image(image, None);
        }
        *self = Self::default();
    }

    pub fn commit(&mut self) {
        self.active = self.selected;
    }

    fn replace(&mut self, choices: Vec<Choice>) -> Cape {
        self.failed = choices.iter().any(|item| item.thumbnail.is_none());
        self.active = choices.iter().position(|item| item.cape.active);
        self.choices = Some(choices);
        self.select(self.active)
    }

    fn select(&mut self, selection: Option<usize>) -> Cape {
        self.selected = selection;
        self.item(self.selected)
            .map_or(Cape::Hidden, |item| item.texture.clone())
    }

    fn edit(&self) -> Option<SkinEdit> {
        (self.active != self.selected)
            .then(|| SkinEdit::Cape(self.item(self.selected).map(|item| item.cape.id)))
    }

    fn item(&self, index: Option<usize>) -> Option<&Choice> {
        self.choices.as_ref()?.get(index?)
    }
}

impl AccountsPanel {
    pub(super) fn load_capes(&mut self, cx: &mut Context<'_, Self>) {
        let Some(key) = self.appearance.key else {
            return;
        };
        let capes = &self.appearance.capes;
        if !matches!(key.id(), AccountId::Microsoft(_))
            || capes.loading.is_some()
            || capes.choices.is_some()
        {
            return;
        }
        let Some(request) = self.selected().and_then(SkinRequest::for_account) else {
            return;
        };
        let Some(service) = self.service.clone() else {
            return;
        };
        let proxy = self.proxy.clone();
        let runtime = self.events.runtime();
        let job = cx.background_spawn(async move {
            request
                .capes(&runtime, service, key, proxy)
                .await
                .map(|list| list.into_iter().map(Choice::decode).collect())
        });
        self.appearance.capes.loading = Some(cx.spawn(async move |view, cx| {
            let result = job.await;
            view.update(cx, |panel, cx| panel.finish_capes(key, result, cx))
                .unwrap_or_else(|error| tracing::debug!(%error, "Account view closed"));
        }));
        cx.notify();
    }

    fn finish_capes(
        &mut self,
        key: super::AccountKey,
        result: Result<Vec<Choice>, String>,
        cx: &mut Context<'_, Self>,
    ) {
        if self.appearance.key != Some(key) {
            return;
        }
        let capes = &mut self.appearance.capes;
        capes.loading = None;
        match result {
            Ok(choices) => {
                Arc::make_mut(&mut self.appearance.equipment).cape = capes.replace(choices);
                self.sync_armor(cx);
            }
            Err(error) => {
                tracing::debug!(%error, "Cape inventory unavailable");
                capes.failed = true;
                cx.notify();
            }
        }
    }

    fn select_cape(&mut self, index: Option<usize>, cx: &mut Context<'_, Self>) {
        if self.controls_disabled() {
            return;
        }
        Arc::make_mut(&mut self.appearance.equipment).cape = self.appearance.capes.select(index);
        self.show_back(cx);
        self.sync_armor(cx);
    }

    fn apply_cape(&mut self, cx: &mut Context<'_, Self>) {
        if let Some(edit) = self.appearance.capes.edit() {
            self.edit_skin(edit, super::collection::Pending::Cape, cx);
        }
    }
}

impl AccountsPanel {
    pub(super) fn cape_options(&self, cx: &Context<'_, Self>) -> Option<Div> {
        let mut panel = view::card(cx).child(view::title("studio.cape", cx));
        if self.appearance.capes.loading.is_some() {
            return Some(panel.child(cape_placeholders(cx)));
        }
        if self.appearance.capes.failed {
            panel = panel.child(self.cape_retry(cx));
        }
        let Some(items) = &self.appearance.capes.choices else {
            return self.appearance.capes.failed.then_some(panel);
        };
        if items.is_empty() {
            return Some(
                panel.child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child(tr(cx, "studio.cape-empty")),
                ),
            );
        }
        Some(
            panel
                .child(self.cape_grid(items, cx))
                .child(self.cape_actions(cx)),
        )
    }

    fn cape_retry(&self, cx: &Context<'_, Self>) -> Div {
        h_flex()
            .gap_2()
            .flex_wrap()
            .child(tr(cx, "studio.cape-failed"))
            .child(
                library::button("retry-capes", Tone::Subtle, cx)
                    .label(tr(cx, "studio.retry"))
                    .disabled(
                        self.controls_disabled()
                            || self.appearance.capes.active != self.appearance.capes.selected,
                    )
                    .on_click(cx.listener(|panel, _, _, cx| {
                        panel.appearance.capes.clear(cx);
                        panel.load_capes(cx);
                    })),
            )
    }

    fn cape_grid(&self, items: &[Choice], cx: &Context<'_, Self>) -> Div {
        let capes = &self.appearance.capes;
        let tile = |index| {
            capes
                .tile(index, self.controls_disabled(), cx)
                .on_click(cx.listener(move |panel, _, _, cx| panel.select_cape(index, cx)))
        };
        h_flex()
            .flex_wrap()
            .gap_2()
            .child(tile(None))
            .children((0..items.len()).map(|index| tile(Some(index))))
    }

    fn cape_actions(&self, cx: &Context<'_, Self>) -> Div {
        let name = self
            .appearance
            .capes
            .label(self.appearance.capes.selected, cx)
            .to_owned();
        let active = self.appearance.capes.active;
        h_flex()
            .gap_2()
            .flex_wrap()
            .child(div().flex_1().min_w(px(80.)).truncate().child(name))
            .when(
                self.appearance.capes.active != self.appearance.capes.selected,
                |row| {
                    row.child(
                        library::button("cancel-cape", Tone::Plain, cx)
                            .disabled(self.controls_disabled())
                            .label(tr(cx, "accounts.offline.cancel"))
                            .on_click(
                                cx.listener(move |view, _, _, cx| view.select_cape(active, cx)),
                            ),
                    )
                    .child(
                        primary_button("apply-cape", self.controls_disabled(), cx)
                            .label(tr(cx, "studio.apply-cape"))
                            .on_click(cx.listener(|view, _, _, cx| view.apply_cape(cx))),
                    )
                },
            )
    }
}

fn cape_placeholders(cx: &App) -> impl IntoElement + use<> {
    let tiles = (0..3usize).map(|slot| {
        div()
            .id(("cape-placeholder", slot))
            .child(skeleton_block(cx).w(px(68.)).h(px(86.)).rounded_lg())
    });
    skeleton_group("studio-capes-loading", tr(cx, "studio.cape-loading"))
        .gap_3()
        .child(h_flex().gap_2().flex_wrap().children(tiles))
        .child(skeleton_line("name", 0.36, cx))
}

impl Capes {
    fn label(&self, index: Option<usize>, cx: &App) -> &str {
        self.item(index)
            .map_or(tr(cx, "studio.no-cape"), |item| &item.cape.name)
    }

    fn tile(&self, index: Option<usize>, busy: bool, cx: &App) -> Button {
        let name = self.label(index, cx);
        let image = self.item(index).and_then(|item| item.thumbnail.clone());
        let levels = SurfaceLevels::current(cx);
        let selected = index == self.selected;
        let disabled = index.is_some() && image.is_none() && index != self.active;
        let art = match image {
            Some(image) => img(image).w(px(40.)).h(px(64.)).into_any_element(),
            None => Icon::new(DesignIcon::Ban).into_any_element(),
        };
        let id = format!("cape-{index:?}");
        library::button(id.clone(), Tone::Subtle, cx)
            .w(px(68.))
            .h(px(86.))
            .p_0()
            .relative()
            .debug_selector(move || id)
            .disabled(busy || disabled)
            .toggled(selected)
            .accessibility_label(name.to_owned())
            .tooltip(name.to_owned())
            .border_1()
            .border_color(axlauncher_ui::rgba(0))
            .when(selected, |button| {
                button
                    .bg(levels.accent_soft)
                    .border_color(levels.accent_text)
            })
            .child(art)
            .when(index == self.active, |button| {
                button.child(view::worn_marker(cx).bottom_1().right_1())
            })
    }
}
