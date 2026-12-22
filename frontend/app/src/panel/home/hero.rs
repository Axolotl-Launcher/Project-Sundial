// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Home's first section: the current instance over its cover, with the launch row below.

use axlauncher_core::desktop::instance_model::Instance;
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, Anchor, AnyElement, App, Context, DesignIcon, Div, Hsla, Pixels, QuietMenuItem,
    TagKind, div, h_flex, library, linear_color_stop, linear_gradient, px, quiet_dropdown, tag,
    v_flex,
};

use crate::i18n::tr;
use crate::panel::accounts::{AccountPlacement, account_block};
use crate::panel::instances::{loader_kind, loader_label};

use super::launch::{self, HERO};
use super::picker::Placement;
use super::{Geometry, RootView};

const FADE_HEIGHT: Pixels = px(300.);
/// Opacity of the page color at the fade's five evenly spaced stops.
const FADE_STOPS: [f32; 5] = [0., 0.2, 0.6, 0.9, 1.];

impl RootView {
    pub(super) fn home_hero(
        &self,
        geometry: Geometry,
        progress: f32,
        cx: &mut Context<'_, Self>,
    ) -> Div {
        let frame = div()
            .relative()
            .w_full()
            .h(geometry.page)
            .flex_shrink_0()
            .overflow_hidden();
        let instance = self.instances.selected();
        let leaving = (1. - progress / 0.55).clamp(0., 1.);

        if instance.is_none() && leaving == 0. {
            return frame;
        }
        let Some(instance) = instance else {
            return frame.child(self.home_empty(geometry, cx).opacity(leaving));
        };
        let frame = frame.when_some(self.instance_cover(instance), |frame, image| {
            cover(frame, image, cx)
        });
        if leaving == 0. {
            return frame;
        }
        let compact = geometry.inset < super::INSET;
        let content = v_flex()
            .absolute()
            .inset_0()
            .px(geometry.inset)
            .pt(px(if compact { 40. } else { 84. }))
            .pb(px(if compact { 24. } else { 42. }))
            .gap(px(if compact { 28. } else { 64. }))
            .child(self.hero_heading(instance, geometry.name, cx))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .overflow_hidden()
                    .when(compact, |v| v.pr(px(110.)))
                    .child(self.home_recent(cx)),
            )
            .child(self.hero_dock(instance, compact, cx))
            .opacity(leaving);
        frame.child(content)
    }

    /// The instance's icon, its name as the instance picker, and its version tags.
    fn hero_heading(&self, instance: &Instance, size: Pixels, cx: &mut Context<'_, Self>) -> Div {
        let kind = loader_kind(instance);
        let version = instance
            .game()
            .and_then(|game| game.base().map(str::to_owned))
            .unwrap_or_else(|| tr(cx, "instances.no-version").to_owned());

        let tags = h_flex()
            .gap_2()
            .child(tag(
                "home-loader",
                TagKind::Primary,
                if kind == "vanilla" {
                    "Minecraft".into()
                } else {
                    loader_label(kind)
                },
                cx,
            ))
            .child(tag("home-version", TagKind::Primary, version, cx))
            .children(self.quick_summary(cx));
        let id = instance.id();
        let icon = self
            .instance_icon(instance, true, cx)
            .id("home-instance-icon")
            .cursor_pointer()
            .on_click(cx.listener(move |view, _, window, cx| {
                view.show_instance_content(id, window, cx);
            }));
        h_flex().items_start().gap_5().child(icon).child(
            v_flex()
                .min_w_0()
                .gap_2()
                .flex_1()
                .child(self.instance_picker(instance, Placement::Hero(size), cx))
                .child(tags),
        )
    }

    /// The account, the play statistics and the launch actions along the bottom edge.
    fn hero_dock(&self, instance: &Instance, compact: bool, cx: &Context<'_, Self>) -> Div {
        let stats = super::recent::play_stats(instance, cx);
        let id = instance.id();
        let content = library::button("home-instance-content", library::Tone::Normal, cx)
            .h(HERO.height)
            .rounded(px(13.))
            .icon(DesignIcon::Boxes)
            .label(tr(cx, "navigation.instance-content"))
            .on_click(cx.listener(move |view, _, window, cx| {
                view.show_instance_content(id, window, cx);
            }));
        let actions = h_flex()
            .gap_3()
            .child(content)
            .child(self.hero_more(instance, cx))
            .child(self.home_launch_button(instance, HERO, cx));
        h_flex()
            .justify_between()
            .items_end()
            .gap_6()
            .flex_wrap()
            .child(
                h_flex()
                    .gap_8()
                    .children(account_block(&self.accounts, AccountPlacement::Home, cx))
                    .when(!compact, |row| row.child(stats)),
            )
            .child(actions)
    }

    fn hero_more(&self, instance: &Instance, cx: &Context<'_, Self>) -> AnyElement {
        let trigger = library::button("home-instance-more", library::Tone::Normal, cx)
            .size(HERO.height)
            .px_0()
            .rounded(px(13.))
            .icon(DesignIcon::Ellipsis)
            .accessibility_label(tr(cx, "home.more"));
        let directory = instance.location().directory().to_owned();
        let root = cx.weak_entity();
        quiet_dropdown(trigger, Anchor::BottomRight, false, move |menu, _, cx| {
            menu.item(Self::folder_item(root.clone(), directory.clone(), cx))
                .item(Self::home_settings_item(
                    root.clone(),
                    directory.clone(),
                    cx,
                ))
        })
    }

    fn home_settings_item(
        root: axlauncher_ui::WeakEntity<Self>,
        path: std::path::PathBuf,
        cx: &App,
    ) -> QuietMenuItem {
        QuietMenuItem::new(tr(cx, "navigation.settings"))
            .icon(DesignIcon::Settings)
            .on_click(Self::tile_handler(root, move |view, window, cx| {
                view.open_instance_settings(&path, window, cx)
            }))
    }

    /// The first section when there is no instance to show.
    fn home_empty(&self, geometry: Geometry, cx: &Context<'_, Self>) -> Div {
        let none = self.instances.entries().next().is_none();
        let (title, primary) = if none {
            ("home.empty.none", "home.empty.create")
        } else {
            ("home.empty.unselected", "home.empty.choose")
        };
        let action = launch::empty_action("home-empty-primary", primary, HERO, cx)
            .on_click(cx.listener(|view, _, window, cx| view.show_instances(window, cx)));
        let browse = library::button("home-empty-browse", library::Tone::Normal, cx)
            .h(HERO.height)
            .rounded(px(13.))
            .label(tr(cx, "home.empty.browse"))
            .on_click(cx.listener(|view, _, window, cx| {
                view.show_discover(window, cx);
            }));
        v_flex()
            .size_full()
            .px(geometry.inset)
            .justify_center()
            .gap_6()
            .child(super::section_title(tr(cx, title), cx))
            .child(
                h_flex()
                    .gap_3()
                    .child(action)
                    .when(none, |row| row.child(browse)),
            )
            .child(div().children(account_block(&self.accounts, AccountPlacement::Home, cx)))
    }
}

fn cover(frame: Div, artwork: AnyElement, cx: &App) -> Div {
    frame
        .child(
            div()
                .absolute()
                .inset_0()
                .debug_selector(|| "home-instance-cover".into())
                .child(artwork),
        )
        .child(cover_shade(cx))
        .child(page_fade(cx))
}

/// Darkens the cover toward the start edge, where the text sits.
fn cover_shade(cx: &App) -> Div {
    let page = cx.theme().background;
    div().absolute().inset_0().bg(linear_gradient(
        90.,
        linear_color_stop(page.opacity(0.78), 0.),
        linear_color_stop(page.opacity(0.18), 0.75),
    ))
}

/// Fades the cover into the page color so the next section starts without a seam.
fn page_fade(cx: &App) -> Div {
    let page = cx.theme().background;
    let band = FADE_HEIGHT / (FADE_STOPS.len() - 1) as f32;
    let bands = FADE_STOPS.windows(2).map(|stops| {
        let (from, to): (Hsla, Hsla) = (page.opacity(stops[0]), page.opacity(stops[1]));
        div().w_full().h(band).bg(linear_gradient(
            180.,
            linear_color_stop(from, 0.),
            linear_color_stop(to, 1.),
        ))
    });
    v_flex()
        .absolute()
        .left_0()
        .right_0()
        .bottom_0()
        .children(bands)
}
