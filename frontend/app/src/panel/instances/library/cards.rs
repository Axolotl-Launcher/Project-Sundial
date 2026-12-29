// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::{RootView, instance_row};
use crate::{
    i18n::{interpolate, tr},
    launches::Launch,
};
use axlauncher_core::desktop::instance_model::Instance;
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, Anchor, AnyElement, App, Button, ButtonVariants, Context, DesignIcon, Disableable,
    Div, ElementId, FontWeight, QuietMenuItem, Window, div, h_flex,
    library::{self, Tone, button},
    list_meta, px, quiet_dropdown, v_flex,
};

fn cover_play_button(id: ElementId, cx: &App) -> Button {
    let tint = axlauncher_ui::Hsla::from(axlauncher_ui::rgb(0xFF8AB4));
    let style = axlauncher_ui::kit::component::button::ButtonCustomVariant::new(cx)
        .color(tint)
        .foreground(tint)
        .hover(tint.opacity(0.34))
        .active(tint.opacity(0.46));
    Button::new(id)
        .custom(style)
        .border_1()
        .border_color(tint.opacity(0.58))
        .icon_color(tint)
}

impl RootView {
    pub(super) fn instance_tile(&self, entry: &Instance, cx: &mut Context<'_, Self>) -> AnyElement {
        let path = entry.location().directory().to_owned();
        let (cover, badge) = self.library.art.instance_art(entry, false, cx);
        let launch = self.library_play(entry, false, cx);
        let foot = v_flex()
            .w_full()
            .min_w_0()
            .px_3()
            .gap_2()
            .child(self.tile_title(entry, cx))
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
            .rounded(px(19.))
            .p(px(5.))
            .pb(px(15.))
            .bg(library::surface(cx))
            .shadow(axlauncher_ui::panel_shadow(cx))
            .cursor_pointer()
            .hover(|s| s.bg(cx.theme().secondary_hover))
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

    fn launch_details(&self, entry: &Instance, cx: &Context<'_, Self>) -> Option<Button> {
        let path = entry.location().directory();
        if !self.has_crash_report(path) {
            return None;
        }
        let directory = path.to_owned();
        let open = Self::tile_handler(cx.weak_entity(), move |view, window, cx| {
            cx.stop_propagation();
            view.show_crash_report(&directory, window, cx);
        });
        Some(super::super::crash_dialog::details_button(path, open, cx))
    }

    fn tile_title(&self, entry: &Instance, cx: &Context<'_, Self>) -> Div {
        h_flex()
            .w_full()
            .gap_1()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(px(16.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(entry.name().to_owned()),
            )
            .children(
                self.launch_details(entry, cx).map(|button| {
                    button.debug_selector(|| format!("tile-details:{}", entry.name()))
                }),
            )
            .child(self.tile_actions(entry, cx))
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

    pub(in crate::panel) fn library_play(
        &self,
        entry: &Instance,
        large: bool,
        cx: &Context<'_, Self>,
    ) -> Button {
        self.library_play_with_tone(entry, large, Tone::Normal, cx)
    }

    pub(in crate::panel) fn library_play_with_tone(
        &self,
        entry: &Instance,
        large: bool,
        tone: Tone,
        cx: &Context<'_, Self>,
    ) -> Button {
        let directory = entry.location().directory().to_owned();
        let status = self.launches.get(&directory).map(|record| &record.status);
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
                self.launch_block(entry, cx).is_some(),
                DesignIcon::Play,
            )
        };
        let id = if large {
            ElementId::from("instance-content-play")
        } else {
            ElementId::Name(format!("card-launch:{}", directory.display()).into())
        };
        let tone = if large {
            Tone::Strong
        } else if stopping || disabled {
            Tone::Normal
        } else {
            tone
        };
        let accent_icon = !stopping && !disabled && !matches!(tone, Tone::Primary);
        let play = if matches!(tone, Tone::Plain) {
            cover_play_button(id, cx)
        } else {
            button(id, tone, cx).when(accent_icon, |b| b.icon_color(cx.theme().link))
        };
        play.disabled(disabled)
            .icon(icon)
            .accessibility_label(format!("{} · {}", tr(cx, label), entry.name()))
            .label(tr(cx, label))
            .rounded_full()
            .h(px(if large { 40. } else { 36. }))
            .min_w(px(if large { 115. } else { 84. }))
            .on_click(cx.listener(move |view, _, window, cx| {
                cx.stop_propagation();
                view.handle_row_action(&directory, action, window, cx)
            }))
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

    pub(in crate::panel) fn tile_handler(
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

    pub(in crate::panel) fn favorite(&self, entry: &Instance) -> bool {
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

    pub(in crate::panel) fn folder_item(
        root: axlauncher_ui::WeakEntity<RootView>,
        path: std::path::PathBuf,
        cx: &App,
    ) -> QuietMenuItem {
        QuietMenuItem::new(tr(cx, "library.folder"))
            .icon(DesignIcon::Folder)
            .on_click(Self::tile_handler(root, move |view, window, cx| {
                view.open_instance_folder(&path, window, cx)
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

    pub(super) fn render_instance(
        &self,
        index: usize,
        entry: &Instance,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        use axlauncher_ui::{ListRowKind, list_meta_line, list_primary, list_row, list_title};
        let path = entry.location().directory().to_owned();
        let kind = ListRowKind::Instance;
        let badge = self.library.art.instance_badge(entry, false, cx);
        let title = list_title(kind, entry.name().to_owned(), false, cx);
        let root = entry.location().label(tr(cx, "settings.workspace.label"));
        let status = self.launches.get(&path).and_then(|record| {
            let status = &record.status;
            let game = entry.game()?;
            (status.is_active()
                || game.version().or_else(|| game.base()) == Some(record.version.as_str()))
            .then(|| status.message(crate::i18n::language(cx)).into_owned())
        });
        let meta = list_meta_line()
            .children(status.map(|message| list_meta(None, message, cx)))
            .child(list_meta(Some(DesignIcon::Folder.into()), root, cx));
        let details = self
            .launch_details(entry, cx)
            .map(|button| button.debug_selector(|| format!("row-details:{}", entry.name())));
        let actions = h_flex()
            .gap_2()
            .flex_shrink_0()
            .children(details)
            .child(
                self.library_play(entry, false, cx)
                    .debug_selector(|| format!("row-play:{}", entry.name())),
            )
            .child(self.tile_actions(entry, cx));
        list_row(
            ElementId::Name(format!("instance-row:{}", path.display()).into()),
            kind,
            index,
            false,
            cx,
        )
        .debug_selector(|| format!("instance-row:{}", entry.name()))
        .cursor_pointer()
        .hover(|s| s.bg(cx.theme().list_hover))
        .on_click(cx.listener(move |view, _, window, cx| view.open_tile(&path, false, window, cx)))
        .child(
            badge
                .size(px(48.))
                .debug_selector(|| format!("row-badge:{}", entry.name())),
        )
        .child(list_primary(kind, title).child(meta))
        .child(Self::version_line(entry, cx))
        .child(actions)
        .into_any_element()
    }
}
