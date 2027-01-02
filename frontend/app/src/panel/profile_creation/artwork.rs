// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::path::PathBuf;
use std::sync::Arc;

use axlauncher_core::desktop::events::DesktopEvents;
use axlauncher_core::desktop::instance_queries::{InstanceArt, preview_artwork};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, AnyElement, App, AsyncApp, Button, Context, DesignIcon, Disableable, Div,
    ElementId, Icon, Image, ImageFormat, IntoElement, Label, ObjectFit, Pixels, SharedString,
    Sizable, WeakEntity, choose_file, div, h_flex, img, px, v_flex,
};

use crate::i18n::tr;

use super::widgets::field;
use super::{CreationArtwork, ProfileCreation};

#[derive(Default)]
struct ArtworkSlot {
    source: Option<PathBuf>,
    preview: Option<Arc<Image>>,
    error: Option<SharedString>,
    revision: u64,
}

#[derive(Default)]
pub(super) struct ArtworkSelection {
    icon: ArtworkSlot,
    cover: ArtworkSlot,
}

impl ArtworkSelection {
    fn slot(&self, kind: InstanceArt) -> &ArtworkSlot {
        match kind {
            InstanceArt::Icon => &self.icon,
            InstanceArt::Cover => &self.cover,
        }
    }

    fn slot_mut(&mut self, kind: InstanceArt) -> &mut ArtworkSlot {
        match kind {
            InstanceArt::Icon => &mut self.icon,
            InstanceArt::Cover => &mut self.cover,
        }
    }

    pub(super) fn clear(&mut self) {
        for slot in [&mut self.icon, &mut self.cover] {
            slot.revision += 1;
            slot.source = None;
            slot.preview = None;
            slot.error = None;
        }
    }

    pub(super) fn selection(&self) -> CreationArtwork {
        CreationArtwork {
            icon: self.icon.source.clone(),
            cover: self.cover.source.clone(),
        }
    }

    fn error(&self) -> Option<SharedString> {
        self.icon.error.clone().or_else(|| self.cover.error.clone())
    }
}

impl ProfileCreation {
    pub(super) fn choose_artwork(&mut self, kind: InstanceArt, cx: &mut Context<'_, Self>) {
        if self.disabled() || self.artwork_locked(cx) {
            return;
        }
        let selection = choose_file(tr(cx, artwork_prompt(kind)), cx);
        let events = self.events.clone();
        let revision = {
            let slot = self.artwork.slot_mut(kind);
            slot.revision += 1;
            slot.revision
        };
        cx.spawn(async move |view, cx| {
            let picked = pick_artwork(kind, selection, &events).await;
            Self::settle_artwork(view, cx, kind, revision, picked);
        })
        .detach();
    }

    fn apply_picked_artwork(
        &mut self,
        kind: InstanceArt,
        revision: u64,
        picked: PickedArtwork,
        cx: &mut Context<'_, Self>,
    ) {
        let slot = self.artwork.slot_mut(kind);
        if slot.revision != revision {
            return;
        }
        match picked {
            PickedArtwork::Cancelled => {}
            PickedArtwork::Failed(error) => slot.error = Some(error.into()),
            PickedArtwork::Ready(path, Ok(bytes)) => {
                slot.source = Some(path);
                slot.preview = Some(Arc::new(Image::from_bytes(ImageFormat::Png, bytes)));
                slot.error = None;
            }
            PickedArtwork::Ready(_, Err(error)) => slot.error = Some(error.into()),
        }
        cx.notify();
    }

    fn clear_artwork(&mut self, kind: InstanceArt, cx: &mut Context<'_, Self>) {
        let slot = self.artwork.slot_mut(kind);
        slot.revision += 1;
        slot.source = None;
        slot.preview = None;
        slot.error = None;
        cx.notify();
    }

    fn settle_artwork(
        view: WeakEntity<Self>,
        cx: &mut AsyncApp,
        kind: InstanceArt,
        revision: u64,
        picked: PickedArtwork,
    ) {
        axlauncher_expected_discard::discard_expected(
            view.update(cx, |form, cx| {
                form.apply_picked_artwork(kind, revision, picked, cx)
            }),
            axlauncher_expected_discard::DiscardReason::EntityGone,
        );
    }

    fn artwork_locked(&self, cx: &App) -> bool {
        self.destination.selected(cx).is_some()
    }

    #[cfg(test)]
    pub(super) fn seed_artwork_for_test(&mut self, kind: InstanceArt, source: PathBuf) {
        let slot = self.artwork.slot_mut(kind);
        slot.revision += 1;
        slot.source = Some(source);
    }

    #[cfg(test)]
    pub(super) fn artwork_source_for_test(&self, kind: InstanceArt) -> Option<&PathBuf> {
        self.artwork.slot(kind).source.as_ref()
    }

    #[cfg(test)]
    pub(super) fn artwork_revision_for_test(&self, kind: InstanceArt) -> u64 {
        self.artwork.slot(kind).revision
    }

    #[cfg(test)]
    pub(super) fn apply_artwork_for_test(
        &mut self,
        kind: InstanceArt,
        revision: u64,
        source: PathBuf,
        cx: &mut Context<'_, Self>,
    ) {
        self.apply_picked_artwork(
            kind,
            revision,
            PickedArtwork::Ready(source, Ok(Vec::new())),
            cx,
        );
    }

    pub(super) fn destination_changed(&mut self, cx: &mut Context<'_, Self>) {
        if self.artwork_locked(cx) {
            self.artwork.clear();
        }
        cx.notify();
    }

    pub(super) fn artwork_fields(&self, disabled: bool, cx: &mut Context<'_, Self>) -> Div {
        let busy = disabled || self.artwork_locked(cx);
        h_flex()
            .w_full()
            .items_start()
            .gap_3()
            .child(
                field(
                    "creation-artwork-icon-label",
                    tr(cx, "instances.create.artwork.icon"),
                    v_flex()
                        .gap_2()
                        .child(self.artwork_preview(InstanceArt::Icon, px(56.), px(56.), cx))
                        .child(self.artwork_actions(InstanceArt::Icon, busy, cx)),
                )
                .flex_shrink_0(),
            )
            .child(
                field(
                    "creation-artwork-cover-label",
                    tr(cx, "instances.create.artwork.cover"),
                    v_flex()
                        .gap_2()
                        .child(self.artwork_preview(InstanceArt::Cover, px(168.), px(56.), cx))
                        .child(self.artwork_actions(InstanceArt::Cover, busy, cx)),
                )
                .flex_1()
                .min_w_0(),
            )
            .children(self.artwork_note(cx))
    }

    fn artwork_preview(
        &self,
        kind: InstanceArt,
        width: Pixels,
        height: Pixels,
        cx: &App,
    ) -> AnyElement {
        if let Some(image) = &self.artwork.slot(kind).preview {
            return img(image.clone())
                .w(width)
                .h(height)
                .rounded(px(8.))
                .object_fit(ObjectFit::Cover)
                .into_any_element();
        }
        div()
            .w(width)
            .h(height)
            .rounded(px(8.))
            .border_1()
            .border_color(cx.theme().border)
            .flex()
            .items_center()
            .justify_center()
            .child(
                Icon::new(DesignIcon::Image)
                    .size(px(20.))
                    .text_color(cx.theme().muted_foreground),
            )
            .into_any_element()
    }

    fn artwork_actions(&self, kind: InstanceArt, busy: bool, cx: &mut Context<'_, Self>) -> Div {
        let name = artwork_name(kind);
        let choose = Button::new(ElementId::Name(
            format!("creation-artwork-choose-{name}").into(),
        ))
        .small()
        .label(tr(cx, artwork_prompt(kind)))
        .disabled(busy)
        .on_click(cx.listener(move |form, _, _, cx| form.choose_artwork(kind, cx)));
        let remove = Button::new(ElementId::Name(
            format!("creation-artwork-remove-{name}").into(),
        ))
        .small()
        .label(tr(cx, "instances.create.artwork.remove"))
        .disabled(busy)
        .on_click(cx.listener(move |form, _, _, cx| form.clear_artwork(kind, cx)));
        let has_image = self.artwork.slot(kind).source.is_some();
        h_flex()
            .gap_2()
            .child(choose)
            .when(has_image, |row| row.child(remove))
    }

    fn artwork_note(&self, cx: &App) -> Option<AnyElement> {
        let (key, color) = if self.artwork_locked(cx) {
            (
                "instances.create.artwork.instance-only",
                cx.theme().muted_foreground,
            )
        } else {
            let error = self.artwork.error()?;
            return Some(
                Label::new(error)
                    .id("creation-artwork-error")
                    .text_sm()
                    .text_color(cx.theme().danger)
                    .into_any_element(),
            );
        };
        Some(
            Label::new(tr(cx, key))
                .id("creation-artwork-note")
                .text_sm()
                .text_color(color)
                .into_any_element(),
        )
    }
}

enum PickedArtwork {
    Cancelled,
    Failed(String),
    Ready(PathBuf, Result<Vec<u8>, String>),
}

async fn pick_artwork(
    kind: InstanceArt,
    selection: impl Future<Output = Result<Option<PathBuf>, String>>,
    events: &DesktopEvents,
) -> PickedArtwork {
    let path = match selection.await {
        Ok(Some(path)) => path,
        Ok(None) => return PickedArtwork::Cancelled,
        Err(error) => return PickedArtwork::Failed(error),
    };
    let preview = preview_artwork(kind, path.clone(), events)
        .await
        .map_err(|error| error.to_string());
    PickedArtwork::Ready(path, preview)
}

fn artwork_name(kind: InstanceArt) -> &'static str {
    match kind {
        InstanceArt::Icon => "icon",
        InstanceArt::Cover => "cover",
    }
}

fn artwork_prompt(kind: InstanceArt) -> &'static str {
    match kind {
        InstanceArt::Icon => "instances.create.artwork.choose-icon",
        InstanceArt::Cover => "instances.create.artwork.choose-cover",
    }
}
