// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! The selected skin stays on the stage while the gallery scrolls.
use super::{AccountsPanel, collection::Choice, texture, view::title};
use crate::i18n::{interpolate, tr};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, Button, ConfirmationKind, Context, DesignIcon, Disableable, Div, ObjectFit,
    Pixels, RenderImage, StyledImage, SurfaceLevels, Window, div, h_flex, img,
    library::{self, Tone},
    motion, open_quiet_confirmation, primary_button, px, v_flex,
};
use std::sync::Arc;

impl AccountsPanel {
    pub(super) fn gallery(&self, panel_width: Pixels, cx: &Context<'_, Self>) -> Div {
        let available = f32::from(panel_width) - 16.;
        let columns = ((available + 12.) / 119.).floor().max(2.);
        let width = px(((available + 12.) / columns).floor() - 12.);
        let entries = self.appearance.library.tiles();
        let has_saved = entries.len() > 0;
        let worn = if self.selected().is_some() && self.skin_ready() {
            self.appearance.library.worn()
        } else {
            None
        };
        let mut saved = grid();
        for (choice, name, image) in entries {
            saved = saved.child(self.tile(choice, name, image, worn, width, cx));
        }
        let mut presets = grid();
        let slim = self.appearance.studio.read(cx).arm_model().unwrap_or(false);
        for (name, image) in texture::NAMES
            .into_iter()
            .zip(super::model::preset_thumbnails(slim))
        {
            presets = presets.child(self.tile(
                Choice::Preset(name),
                name,
                image.clone(),
                worn,
                width,
                cx,
            ));
        }
        v_flex()
            .gap_3()
            .w_full()
            .flex_shrink_0()
            .when(has_saved, |v| v.child(saved))
            .when(has_saved || self.selected().is_none(), |panel| {
                panel.child(title("studio.defaults", cx))
            })
            .child(presets)
    }

    fn tile(
        &self,
        choice: Choice,
        name: &str,
        image: Arc<RenderImage>,
        worn: Option<Choice>,
        width: Pixels,
        cx: &Context<'_, Self>,
    ) -> Button {
        let active = self.appearance.library.selection == Some(choice);
        let equipped = worn == Some(choice);
        let label = if equipped {
            interpolate(tr(cx, "studio.wearing"), &[("name", name)])
        } else {
            name.to_owned()
        };
        let id = match choice {
            Choice::Preset(name) => format!("skin-{name}"),
            Choice::Saved(index) => format!("saved-skin-{index}"),
        };
        let levels = SurfaceLevels::current(cx);
        let body = tile_body(name, image, equipped, cx);
        library::button(id.clone(), Tone::Subtle, cx)
            .w(width)
            .h(px(164.))
            .rounded(px(14.))
            .px_0()
            .py_0()
            .flex_shrink_0()
            .border_1()
            .border_color(library::surface(cx))
            .when(active, |b| {
                b.bg(levels.accent_soft).border_color(levels.accent_text)
            })
            .disabled(self.working)
            .toggled(active)
            .accessibility_label(label.clone())
            .tooltip(label)
            .debug_selector(move || id)
            .child(body)
            .on_click(cx.listener(move |panel, _, _, cx| panel.preview(Some(choice), None, cx)))
    }

    pub(super) fn skin_header(&self, inset: Pixels, cx: &Context<'_, Self>) -> Option<Div> {
        self.selected()?;
        let heading = if self.appearance.library.tiles().len() == 0 {
            "studio.defaults"
        } else {
            "studio.saved"
        };
        let header = h_flex()
            .w_full()
            .justify_between()
            .flex_wrap()
            .gap_2()
            .child(title(heading, cx))
            .child(self.toolbar(cx));
        Some(
            v_flex()
                .pr(inset)
                .pb_3()
                .gap_2()
                .flex_shrink_0()
                .child(header)
                .when(self.appearance.lookup_failed, |panel| {
                    panel.child(self.retry_skin(cx))
                }),
        )
    }

    fn toolbar(&self, cx: &Context<'_, Self>) -> Div {
        let busy = self.controls_disabled() || self.appearance.library.choosing_file();
        let saved =
            self.skin_ready() && matches!(self.appearance.library.worn(), Some(Choice::Saved(_)));
        let label = if saved {
            "studio.bookmarked"
        } else {
            "studio.save"
        };
        let save =
            library::icon_button("save-current-skin", DesignIcon::Bookmark, tr(cx, label), cx)
                .toggled(saved)
                .disabled(busy || saved || !self.skin_ready())
                .on_click(cx.listener(|panel, _, _, cx| panel.save_current(cx)));
        let reset = library::icon_button(
            "default-skin",
            DesignIcon::RotateCcw,
            tr(cx, "studio.default"),
            cx,
        )
        .disabled(busy || !self.skin_ready())
        .on_click(cx.listener(|panel, _, window, cx| panel.confirm_reset(window, cx)));
        let import = library::button("import-skin", Tone::Normal, cx)
            .icon(DesignIcon::Import)
            .label(tr(cx, "studio.import"))
            .debug_selector(|| "import-skin".into())
            .loading(self.appearance.library.choosing_file())
            .disabled(busy)
            .on_click(cx.listener(|panel, _, _, cx| panel.import(cx)));
        h_flex()
            .gap_2()
            .child(save)
            .when(
                self.selected()
                    .is_some_and(|account| account.server().is_none()),
                |row| row.child(reset),
            )
            .child(import)
    }

    fn retry_skin(&self, cx: &Context<'_, Self>) -> Div {
        h_flex()
            .gap_2()
            .justify_between()
            .flex_wrap()
            .child(
                div()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child(tr(cx, "studio.failed")),
            )
            .child(
                library::button("retry-skin", Tone::Subtle, cx)
                    .icon(DesignIcon::RefreshCw)
                    .label(tr(cx, "studio.retry"))
                    .disabled(self.controls_disabled())
                    .on_click(cx.listener(|panel, _, _, cx| panel.refresh_appearance(cx))),
            )
    }

    fn confirm_reset(&self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let Some(key) = self.appearance.key else {
            return;
        };
        let Some(account) = self.selected() else {
            return;
        };
        let panel = cx.weak_entity();
        let description = interpolate(tr(cx, "studio.reset-body"), &[("name", account.name())]);
        let title = tr(cx, "studio.default");
        let actions = (tr(cx, "accounts.offline.cancel"), title);
        open_quiet_confirmation(
            window,
            cx,
            ConfirmationKind::Standard,
            title,
            description,
            actions,
            move |_, cx| {
                panel
                    .update(cx, |panel, cx| panel.reset_skin(key, cx))
                    .unwrap_or_else(|error| tracing::debug!(%error,"Account center closed"));
            },
        );
    }

    fn reset_skin(
        &mut self,
        key: axlauncher_core::desktop::accounts::AccountKey,
        cx: &mut Context<'_, Self>,
    ) {
        if self.appearance.key == Some(key) {
            self.apply_preview(true, cx);
        }
    }

    fn confirm_remove_skin(&self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let Some(key) = self.appearance.key else {
            return;
        };
        let Some(item) = self.appearance.library.selected_skin() else {
            return;
        };
        let png = item.png.clone();
        let panel = cx.weak_entity();
        let title = tr(cx, "studio.remove");
        let description = interpolate(tr(cx, "studio.remove-body"), &[("name", &item.name)]);
        let actions = (tr(cx, "accounts.offline.cancel"), tr(cx, "accounts.remove"));
        open_quiet_confirmation(
            window,
            cx,
            ConfirmationKind::Destructive,
            title,
            description,
            actions,
            move |_, cx| {
                panel
                    .update(cx, |panel, cx| panel.remove_saved(key, png.clone(), cx))
                    .unwrap_or_else(|error| tracing::debug!(%error,"Account center closed"));
            },
        );
    }

    pub(super) fn skin_actions(&self, inset: Pixels, cx: &Context<'_, Self>) -> Option<Div> {
        let choice = self.appearance.library.selection;
        let provider = self.selected().and_then(|account| account.server());
        if choice.is_none() && provider.is_none() {
            return None;
        }
        let mut bar = h_flex()
            .w_full()
            .gap_2()
            .justify_between()
            .flex_wrap()
            .flex_shrink_0()
            .py_3()
            .pr(inset);
        if choice.is_some()
            && let Some(slim) = self.appearance.studio.read(cx).arm_model()
        {
            bar = bar.child(self.model_picker(slim, cx));
        }
        let mut buttons = h_flex().gap_2().justify_end().flex_wrap().flex_shrink_0();
        if matches!(choice, Some(Choice::Saved(_))) {
            let remove = library::icon_button(
                "remove-skin",
                DesignIcon::Trash,
                tr(cx, "studio.remove"),
                cx,
            )
            .disabled(self.controls_disabled())
            .on_click(cx.listener(|panel, _, window, cx| panel.confirm_remove_skin(window, cx)));
            buttons = buttons.child(remove);
        }
        if choice.is_some() {
            let undo = library::button("restore-skin", Tone::Subtle, cx)
                .debug_selector(|| "restore-skin".into())
                .label(tr(cx, "accounts.offline.cancel"))
                .disabled(self.working)
                .on_click(cx.listener(|panel, _, _, cx| panel.preview(None, None, cx)));
            buttons = buttons.child(undo);
        }
        buttons = buttons.children(self.apply_button(cx));
        let actions = bar.child(buttons).relative();
        Some(v_flex().flex_shrink_0().child(motion::rise_in(
            actions,
            "skin-preview-actions",
            px(0.),
            px(10.),
        )))
    }

    fn apply_button(&self, cx: &Context<'_, Self>) -> Option<Button> {
        let account = self.selected()?;
        if let Some(server) = account.server() {
            let url = server.url().to_owned();
            return Some(
                library::button("manage-provider", Tone::Normal, cx)
                    .icon(DesignIcon::ExternalLink)
                    .label(tr(cx, "studio.provider"))
                    .on_click(move |_, _, cx| cx.open_url(&url)),
            );
        }
        let required = self.required_model(cx);
        let label = match required {
            Some(true) => "studio.requires-slim",
            Some(false) => "studio.requires-classic",
            None if !account.id().is_online() => "studio.apply-local",
            None => "studio.apply",
        };
        let disabled = required.is_some()
            || self.controls_disabled()
            || !self.skin_ready()
            || !self.appearance.studio.read(cx).preview_changed();
        Some(
            primary_button("apply-skin", disabled, cx)
                .debug_selector(|| "apply-skin".into())
                .label(tr(cx, label))
                .loading(self.appearance.library.applying() || self.appearance.lookup.is_some())
                .on_click(cx.listener(|panel, _, _, cx| panel.apply_preview(false, cx))),
        )
    }

    fn model_picker(&self, slim: bool, cx: &Context<'_, Self>) -> Div {
        let mut track = library::track(cx);
        let choice = self.appearance.library.selection;
        for (key, narrow) in [("studio.classic", false), ("studio.slim", true)] {
            track = track.child(
                library::choice(key, slim == narrow, cx)
                    .debug_selector(move || key.into())
                    .label(tr(cx, key))
                    .disabled(self.working)
                    .on_click(
                        cx.listener(move |panel, _, _, cx| panel.preview(choice, Some(narrow), cx)),
                    ),
            );
        }
        track
    }
}

fn tile_body(name: &str, image: Arc<RenderImage>, equipped: bool, cx: &axlauncher_ui::App) -> Div {
    let marker = super::view::worn_marker(cx).top_2().right_2();
    v_flex()
        .relative()
        .items_center()
        .justify_center()
        .gap_1()
        .size_full()
        .child(
            img(image)
                .w_full()
                .h(px(120.))
                .object_fit(ObjectFit::Contain),
        )
        .child(
            div()
                .text_sm()
                .text_center()
                .truncate()
                .w_full()
                .px_2()
                .child(name.to_owned()),
        )
        .when(equipped, |body| {
            body.child(marker.debug_selector(|| "worn-skin".into()))
        })
}

fn grid() -> Div {
    h_flex().items_start().w_full().flex_wrap().gap(px(12.))
}
