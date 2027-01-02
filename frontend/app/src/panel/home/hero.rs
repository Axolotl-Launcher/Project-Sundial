// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_core::desktop::instance_model::Instance;
use axlauncher_ui::kit::base::{ElementExt as _, Presence, Transition};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, Anchor, AnyElement, App, Context, DesignIcon, Div, Icon, Pixels, QuietMenuItem,
    TagKind, Window, div, h_flex, home_backdrop, library, px, quiet_dropdown, tag, v_flex,
};
use std::path::PathBuf;

use crate::i18n::tr;
use crate::panel::accounts::{AccountPlacement, account_block};
use crate::panel::instances::{loader_kind, loader_label};

use super::launch::{self, HERO};
use super::picker::Placement;
use super::{Geometry, RootView, TITLE_ARROW, TITLE_GUTTER};

pub(in crate::panel) type BrowseResources<V> =
    fn(&mut V, &mut axlauncher_ui::Window, &mut Context<'_, V>);

impl RootView {
    fn measure_height(measured: &std::cell::Cell<Pixels>, height: Pixels, window: &Window) {
        if (measured.replace(height) - height).abs() > px(1.) {
            window.request_animation_frame();
        }
    }

    fn previous_art(
        &mut self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Option<(PathBuf, f32)> {
        let path = self.home.titles.previous.as_ref()?;
        let entry = self.instances.selected()?;
        if !self.instance_art_ready(entry) {
            return Some((path.clone(), 1.));
        }
        let id = axlauncher_ui::ElementId::Name(format!("home-art:{}", path.display()).into());
        let progress = Presence::new(id, true)
            .transition(Transition::new(axlauncher_ui::motion::SWAP_DURATION))
            .sample(window, cx)
            .progress;
        if progress < 1. && !axlauncher_ui::mode::reduced_motion(cx) {
            return Some((path.clone(), 1. - progress));
        }
        self.home.titles.previous = None;
        None
    }

    fn foreground_opacity(window: &mut Window, cx: &mut Context<'_, Self>) -> f32 {
        Presence::new("home-foreground", true)
            .transition(Transition::new(axlauncher_ui::motion::FADE_DURATION))
            .sample(window, cx)
            .progress
    }

    fn hero_frame(height: Pixels) -> Div {
        div()
            .relative()
            .w_full()
            .h(height)
            .flex_shrink_0()
            .overflow_hidden()
    }

    pub(super) fn home_hero(
        &mut self,
        geometry: Geometry,
        progress: f32,
        browse: BrowseResources<Self>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Div {
        let titles = self.title_frame(window, cx);
        let art = self.previous_art(window, cx);
        let instance = self.instances.selected();
        let leaving = (1. - progress / 0.55).clamp(0., 1.);

        let empty_library = instance.is_none() && self.instances.entries().next().is_none();
        let previous = art
            .as_ref()
            .and_then(|(path, opacity)| Some((self.instances.find(path)?, *opacity)));
        let overlay = previous
            .map(|(old, opacity)| (self.instance_cover(old), opacity))
            .or_else(|| self.loading_cover(instance?, window, cx));
        let backdrop = home_backdrop(
            instance.map(|entry| self.instance_cover(entry)),
            overlay,
            empty_library,
            cx,
        )
        .top(self.home.scroll.offset().clamp(px(0.), geometry.page))
        .min_h(super::sticky::HEIGHT);
        let frame = Self::hero_frame(geometry.page)
            .when_some(instance, |frame, entry| self.track_cover(frame, entry))
            .when_some(previous, |frame, (old, _)| self.track_cover(frame, old))
            .child(backdrop);
        if leaving == 0. {
            return frame;
        }
        let compact = geometry.inset < super::INSET;
        let entrance = Self::foreground_opacity(window, cx);
        let content = v_flex()
            .absolute()
            .inset_0()
            .px(geometry.inset)
            .pt(geometry.heading_top())
            .pb(px(if compact { 24. } else { 42. }))
            .opacity(leaving * entrance);
        let Some(instance) = instance else {
            return frame.child(self.home_empty(content, empty_library, geometry, browse, cx));
        };
        let gap = px(if compact { 28. } else { 64. });
        let quick_play = self.hero_quick_play(compact, titles.reveal, cx);
        let measured = self.home.titles.height.clone();
        let body = v_flex()
            .on_prepaint(move |bounds, window, _| {
                Self::measure_height(&measured, bounds.size.height, window);
            })
            .relative()
            .flex_1()
            .min_h_0()
            .gap(gap)
            .child(self.hero_heading(instance, geometry.name, titles.reveal, previous, cx))
            .child(quick_play)
            .child(Self::title_slot().child(self.title_column(geometry, &titles, cx)));
        let content = content
            .gap(gap)
            .child(body)
            .child(self.hero_dock(instance, compact, cx));
        frame.child(content)
    }

    fn title_slot() -> Div {
        div()
            .absolute()
            .top_0()
            .left(axlauncher_ui::HOME_BADGE_SIDE - TITLE_GUTTER)
            .ml_5()
            .right(TITLE_ARROW + TITLE_GUTTER)
    }

    fn hero_quick_play(&self, compact: bool, reveal: f32, cx: &mut Context<'_, Self>) -> Div {
        div()
            .flex_1()
            .min_h_0()
            .relative()
            .when(compact, |v| v.pr(px(110.)))
            .when(reveal < 1., |v| {
                v.opacity(1. - reveal).child(self.home_quick_play(cx))
            })
            .when(reveal > 0., |v| {
                v.child(div().absolute().inset_0().occlude())
            })
    }

    fn hero_heading(
        &self,
        instance: &Instance,
        size: Pixels,
        reveal: f32,
        previous: Option<(&Instance, f32)>,
        cx: &mut Context<'_, Self>,
    ) -> Div {
        let kind = loader_kind(instance);
        let version = instance
            .game()
            .and_then(|game| game.base().map(str::to_owned))
            .unwrap_or_else(|| tr(cx, "instances.no-version").to_owned());

        let badge = |id: &'static str, icon: DesignIcon, label: String| {
            tag(id, TagKind::Neutral, label, cx)
                .flex_row_reverse()
                .gap_1()
                .child(
                    Icon::new(icon)
                        .size(px(13.))
                        .text_color(cx.theme().muted_foreground),
                )
        };
        let tags = h_flex()
            .gap_2()
            .child(badge(
                "home-loader",
                DesignIcon::Layers,
                if kind == "vanilla" {
                    "Minecraft".into()
                } else {
                    loader_label(kind)
                },
            ))
            .child(badge("home-version", DesignIcon::Tag, version))
            .children(self.quick_summary(cx));
        let id = instance.id();
        let icon = div()
            .relative()
            .flex_shrink_0()
            .child(self.instance_icon(instance, true, cx))
            .when_some(previous, |icon, (old, opacity)| {
                icon.child(
                    self.instance_icon(old, true, cx)
                        .absolute()
                        .top_0()
                        .left_0()
                        .opacity(opacity),
                )
            })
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
                .child(self.instance_picker(instance, Placement::Hero(size, reveal), cx))
                .child(tags.opacity(1. - reveal)),
        )
    }

    fn hero_dock(&self, instance: &Instance, compact: bool, cx: &Context<'_, Self>) -> Div {
        let stats = super::recent::play_stats(instance, cx);
        let id = instance.id();
        let content = super::hero_button(library::button(
            "home-instance-content",
            library::Tone::Normal,
            cx,
        ))
        .debug_selector(|| "home-instance-content".into())
        .icon(DesignIcon::Boxes)
        .accessibility_label(tr(cx, "navigation.instance-content"))
        .child(
            div()
                .text_size(px(17.))
                .line_height(px(24.))
                .child(tr(cx, "navigation.instance-content")),
        )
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
            .items_center()
            .gap_6()
            .flex_wrap()
            .child(
                h_flex()
                    .gap_5()
                    .children(account_block(&self.accounts, AccountPlacement::Home, cx))
                    .when(!compact, |row| row.child(stats)),
            )
            .child(actions)
    }

    fn hero_more(&self, instance: &Instance, cx: &Context<'_, Self>) -> AnyElement {
        let trigger = super::hero_button(library::button(
            "home-instance-more",
            library::Tone::Normal,
            cx,
        ))
        .debug_selector(|| "home-instance-more".into())
        .w(px(48.))
        .px_0()
        .icon(DesignIcon::Ellipsis)
        .accessibility_label(tr(cx, "home.more"));
        let directory = instance.location().directory().to_owned();
        let root = cx.weak_entity();
        let has_guide = self.has_crash_report(&directory);
        quiet_dropdown(trigger, Anchor::BottomRight, false, move |menu, _, cx| {
            let guide = || Self::home_guide_item(root.clone(), directory.clone(), cx);
            menu.when(has_guide, |menu| menu.item(guide()))
                .item(Self::folder_item(root.clone(), directory.clone(), cx))
                .item(Self::home_settings_item(
                    root.clone(),
                    directory.clone(),
                    cx,
                ))
        })
    }

    fn home_guide_item(
        root: axlauncher_ui::WeakEntity<Self>,
        path: PathBuf,
        cx: &App,
    ) -> QuietMenuItem {
        QuietMenuItem::new(tr(cx, "crash.reopen"))
            .icon(DesignIcon::CircleAlert)
            .on_click(Self::tile_handler(root, move |view, window, cx| {
                view.show_crash_report(&path, window, cx)
            }))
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

    fn home_empty(
        &self,
        content: Div,
        empty_library: bool,
        geometry: Geometry,
        browse: BrowseResources<Self>,
        cx: &Context<'_, Self>,
    ) -> Div {
        let size = geometry.name;
        let compact = geometry.inset < super::INSET;
        let (title, primary) = if empty_library {
            ("home.empty.welcome", "library.new")
        } else {
            ("home.empty.unselected", "home.empty.choose")
        };
        let open = if empty_library {
            Self::show_new_instance
        } else {
            Self::show_instances
        };
        let action = launch::empty_action("home-empty-primary", primary, cx)
            .when(compact, |b| b.px_3())
            .debug_selector(|| "home-empty-primary".into())
            .icon(if empty_library {
                DesignIcon::Plus
            } else {
                DesignIcon::LibraryBig
            })
            .on_click(cx.listener(move |view, _, window, cx| open(view, window, cx)));
        let browse = empty_library
            .then(|| Self::browse_resources_button(browse, cx).when(compact, |b| b.px_3()));
        let heading = v_flex()
            .gap_3()
            .pr(px(60.))
            .child(
                super::section_title(tr(cx, title), cx)
                    .text_size(size)
                    .line_height(size * 1.2),
            )
            .when(empty_library, |v| {
                v.child(
                    div()
                        .text_size(px(16.))
                        .line_height(px(24.))
                        .text_color(cx.theme().foreground.opacity(0.85))
                        .child(tr(cx, "home.empty.hint")),
                )
            });
        content.justify_between().child(heading).child(
            h_flex()
                .justify_between()
                .items_center()
                .flex_wrap()
                .gap_4()
                .child(div().children(account_block(&self.accounts, AccountPlacement::Home, cx)))
                .child(h_flex().gap_3().children(browse).child(action)),
        )
    }

    fn browse_resources_button(
        browse: BrowseResources<Self>,
        cx: &Context<'_, Self>,
    ) -> axlauncher_ui::Button {
        super::dock_button(library::button(
            "home-empty-browse",
            library::Tone::Normal,
            cx,
        ))
        .debug_selector(|| "home-empty-browse".into())
        .icon(DesignIcon::Compass)
        .label(tr(cx, "home.empty.browse"))
        .on_click(cx.listener(move |view, _, window, cx| {
            browse(view, window, cx);
        }))
    }
}
