// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::super::{loader_kind, loader_label};
use super::{RootView, instance_row};
use crate::{
    i18n::{interpolate, tr},
    launches::Launch,
};
use axlauncher_core::desktop::{instance_model::Instance, instance_queries::InstanceFolder};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    Anchor, AnyElement, App, Button, Context, DesignIcon, Disableable, Div, ElementId, FontWeight,
    Input, Label, QuietMenuItem, Sizable, Window, card_loader, div, h_flex,
    library::{self, Tone, button},
    list_meta, px, quiet_dropdown, v_flex,
};

impl RootView {
    pub(super) fn instance_tile(
        &self,
        entry: &Instance,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let path = entry.location().directory().to_owned();
        let name = entry.name().to_owned();
        let (cover, badge) = self.instance_art(entry, false, window, cx);
        let launch = self.library_play(entry, false, cx);
        let more = self.tile_actions(entry, cx);
        let title = h_flex()
            .w_full()
            .gap_1()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(px(16.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(name),
            )
            .child(more);
        let foot = v_flex()
            .w_full()
            .min_w_0()
            .px_3()
            .gap_2()
            .child(title)
            .child(Self::version_line(entry, cx))
            .child(Self::time_line(entry, cx));
        v_flex()
            .id(ElementId::Name(
                format!("instance-card:{}", path.display()).into(),
            ))
            .debug_selector(|| format!("instance-tile:{}", entry.name()))
            .relative()
            .w_full()
            .min_w_0()
            .rounded(px(17.))
            .p(px(5.))
            .pb(px(15.))
            .bg(library::surface(cx))
            .cursor_pointer()
            .hover(|s| s.bg(axlauncher_ui::SurfaceLevels::current(cx).raised))
            .on_click(
                cx.listener(move |view, _, window, cx| view.open_tile(&path, false, window, cx)),
            )
            .child(
                cover
                    .debug_selector(|| format!("tile-cover:{}", entry.name()))
                    .h(px(155.)),
            )
            .child(
                h_flex()
                    .w_full()
                    .px_2()
                    .mt(-px(36.))
                    .justify_between()
                    .items_end()
                    .child(badge.debug_selector(|| format!("tile-badge:{}", entry.name())))
                    .child(div().mb_1().child(launch)),
            )
            .child(foot)
            .into_any_element()
    }

    fn open_tile(
        &mut self,
        path: &std::path::Path,
        settings: bool,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.select_instance(path.to_owned(), cx);
        let Some(entry) = self
            .instances
            .selected()
            .filter(|entry| entry.location().directory() == path)
        else {
            return;
        };
        self.library.tools =
            (settings || entry.content_instance().is_none()).then(|| path.to_owned());
        self.show_instance_content(entry.id(), window, cx);
    }

    fn tile_actions(&self, entry: &Instance, cx: &Context<'_, Self>) -> AnyElement {
        let favorite = self.favorite(entry);
        let key = entry.preference_key();
        let readonly = self.settings_readonly() || self.settings_client.is_none();
        let path = entry.location().directory().to_owned();
        let trigger = button(
            ElementId::Name(format!("instance-more:{}", path.display()).into()),
            Tone::Plain,
            cx,
        )
        .debug_selector(|| format!("tile-more:{}", entry.name()))
        .icon(DesignIcon::Ellipsis)
        .tooltip(tr(cx, "instances.more"))
        .accessibility_label(tr(cx, "instances.more"))
        .w(px(27.))
        .h(px(27.))
        .px_0();
        let view = cx.weak_entity();
        let label = tr(
            cx,
            if favorite {
                "library.unfavorite"
            } else {
                "library.favorite"
            },
        );
        quiet_dropdown(trigger, Anchor::TopRight, false, move |menu, _, cx| {
            menu.item(
                Self::favorite_item(label, view.clone(), key.clone(), !favorite).disabled(readonly),
            )
            .item(Self::folder_item(view.clone(), path.clone(), cx))
            .item(Self::settings_item(view.clone(), path.clone(), cx))
        })
    }

    pub(super) fn library_play(
        &self,
        entry: &Instance,
        large: bool,
        cx: &Context<'_, Self>,
    ) -> Button {
        let directory = entry.location().directory().to_owned();
        let status = self.launches.get(&directory).map(|(_, status)| status);
        let action = instance_row::launch_action(status);
        let stopping = action == instance_row::RowAction::Stop;
        let (label, disabled, icon) = if stopping {
            (
                "launch.stop",
                matches!(status, Some(Launch::Stopping)),
                DesignIcon::Square,
            )
        } else {
            (
                "instances.launch",
                self.launch_button_disabled(entry, cx),
                DesignIcon::Play,
            )
        };
        let id = if large {
            ElementId::from("instance-content-play")
        } else {
            ElementId::Name(format!("card-launch:{}", directory.display()).into())
        };
        button(id, if large { Tone::Strong } else { Tone::Normal }, cx)
            .disabled(disabled)
            .icon(icon)
            .label(tr(cx, label))
            .rounded_full()
            .h(px(if large { 40. } else { 36. }))
            .min_w(px(if large { 115. } else { 84. }))
            .on_click(cx.listener(move |view, _, window, cx| {
                cx.stop_propagation();
                view.handle_row_action(&directory, action, window, cx)
            }))
    }

    pub(super) fn version_line(entry: &Instance, cx: &App) -> Div {
        let kind = loader_kind(entry);
        h_flex()
            .gap_4()
            .min_w_0()
            .child(card_loader(kind, loader_label(kind), cx))
            .children(
                entry
                    .game()
                    .and_then(|game| game.base())
                    .map(|v| list_meta(Some(DesignIcon::Tag.into()), v.to_owned(), cx)),
            )
    }

    pub(super) fn time_line(entry: &Instance, cx: &App) -> Div {
        let (seconds, last) = entry.play_history();
        let duration = interpolate(
            tr(cx, "library.duration"),
            &[
                ("hours", &(seconds / 3600).to_string()),
                ("minutes", &format!("{:02}", seconds / 60 % 60)),
            ],
        );
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        let last = match last.map(|time| now.saturating_sub(time) / 86400) {
            None => tr(cx, "library.never").to_owned(),
            Some(0) => tr(cx, "library.today").to_owned(),
            Some(1) => tr(cx, "library.yesterday").to_owned(),
            Some(days) => interpolate(tr(cx, "library.days"), &[("days", &days.to_string())]),
        };
        h_flex()
            .min_w_0()
            .gap_5()
            .child(list_meta(Some(DesignIcon::Clock.into()), duration, cx))
            .child(list_meta(Some(DesignIcon::RotateCcw.into()), last, cx))
    }

    fn tile_handler(
        root: axlauncher_ui::WeakEntity<Self>,
        apply: impl Fn(&mut Self, &mut Window, &mut Context<'_, Self>) + 'static,
    ) -> impl Fn(&mut Window, &mut App) {
        move |window, cx| Self::update_root(&root, cx, |view, cx| apply(view, window, cx))
    }

    fn favorite_item(
        label: &'static str,
        root: axlauncher_ui::WeakEntity<RootView>,
        key: String,
        enabled: bool,
    ) -> QuietMenuItem {
        QuietMenuItem::new(label)
            .icon(DesignIcon::Star)
            .on_click(Self::tile_handler(root, move |view, window, cx| {
                view.save_favorite(key.clone(), enabled, window, cx)
            }))
    }

    pub(super) fn favorite(&self, entry: &Instance) -> bool {
        self.settings
            .as_ref()
            .is_some_and(|settings| settings.is_favorite(entry))
    }

    fn save_favorite(
        &self,
        key: String,
        enabled: bool,
        window: &Window,
        cx: &mut Context<'_, Self>,
    ) {
        use axlauncher_core::desktop::settings::SettingsRequest;
        let Some(service) = self
            .settings_client
            .as_ref()
            .filter(|_| !self.settings_readonly())
        else {
            return;
        };
        self.submit_settings(
            "instance-favorite",
            service.submit(SettingsRequest::InstanceFavorite(key, enabled)),
            Self::favorite_saved,
            window,
            cx,
        );
    }

    fn favorite_saved(
        &mut self,
        result: Result<(), axlauncher_core::desktop::settings::SettingsCommandError>,
        _: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if let Err(error) = result {
            self.show_operation_error(error.to_string());
        }
        cx.notify();
    }

    fn folder_item(
        root: axlauncher_ui::WeakEntity<RootView>,
        path: std::path::PathBuf,
        cx: &App,
    ) -> QuietMenuItem {
        QuietMenuItem::new(tr(cx, "library.folder"))
            .icon(DesignIcon::Folder)
            .on_click(Self::tile_handler(root, move |view, window, cx| {
                view.open_instance_folder(&path, InstanceFolder::Files, window, cx)
            }))
    }
    fn settings_item(
        root: axlauncher_ui::WeakEntity<RootView>,
        path: std::path::PathBuf,
        cx: &App,
    ) -> QuietMenuItem {
        QuietMenuItem::new(tr(cx, "navigation.settings"))
            .icon(DesignIcon::Settings)
            .on_click(Self::tile_handler(root, move |view, window, cx| {
                view.open_tile(&path, true, window, cx)
            }))
    }

    pub(super) fn instance_content_button(
        &self,
        instance: &Instance,
        cx: &Context<'_, Self>,
    ) -> Option<Button> {
        instance.content_instance()?;
        let directory = instance.location().directory();
        let id = instance.id();
        Some(
            Button::new(axlauncher_ui::ElementId::Name(
                format!("instance-content-{}", directory.display()).into(),
            ))
            .label(tr(cx, "instances.content"))
            .small()
            .disabled(self.paths.is_none())
            .on_click(
                cx.listener(move |view, _, window, cx| view.show_instance_content(id, window, cx)),
            ),
        )
    }

    pub(super) fn offline_player(&self, cx: &axlauncher_ui::App) -> impl IntoElement + use<> {
        h_flex()
            .gap_3()
            .child(Label::new(tr(cx, "instances.offline-player")).text_sm())
            .child(
                Input::new(&self.player_input)
                    .id("offline-player-name")
                    .aria_label(tr(cx, "instances.offline-player"))
                    .w_48(),
            )
    }
}
