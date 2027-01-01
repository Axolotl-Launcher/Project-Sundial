// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_core::desktop::instance_model::Instance;
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, Anchor, AnyElement, App, Button, ButtonVariants, Context, DesignIcon, ElementId,
    FontWeight, Icon, Pixels, QuietMenu, QuietMenuItem, WeakEntity, Window, div, h_flex, px,
    quiet_dropdown,
};
use std::time::Duration;

use super::{RootView, TITLE_ARROW, TITLE_GUTTER, recent::version_text};
use crate::i18n::tr;

const TITLE_HOVER_DELAY: Duration = Duration::from_millis(100);

pub(super) enum Placement {
    Hero(Pixels, f32),
    Pinned,
}

impl Placement {
    fn trigger(&self, instance: &Instance, cx: &App) -> Button {
        let (id, side, glyph) = match self {
            Self::Hero(..) => ("home-instance-picker", TITLE_ARROW, 28.),
            Self::Pinned => ("home-pinned-picker", px(28.), 18.),
        };
        let hero = matches!(self, Self::Hero(..));
        let fill = axlauncher_ui::SurfaceLevels::current(cx).card;
        let arrow = h_flex()
            .debug_selector(|| "home-instance-arrow".into())
            .size(side)
            .flex_shrink_0()
            .justify_center()
            .rounded_full()
            .bg(if hero { fill.opacity(0.48) } else { fill })
            .child(
                Icon::new(DesignIcon::ChevronDown)
                    .size(px(glyph))
                    .text_color(cx.theme().sidebar_foreground),
            );
        Button::new(id)
            .ghost()
            .accessibility_label(format!(
                "{} · {}",
                tr(cx, "home.switch-instance"),
                instance.name()
            ))
            .debug_selector(move || id.into())
            .h(side)
            .min_w_0()
            .max_w_full()
            .p_0()
            .rounded(px(if hero { 22. } else { 12. }))
            .when(hero, |button| button.w(side))
            .when(!hero, |button| {
                button.child(
                    h_flex().min_w_0().gap(px(8.)).child(
                        div()
                            .min_w_0()
                            .truncate()
                            .text_size(px(18.))
                            .line_height(px(21.6))
                            .font_weight(FontWeight::BOLD)
                            .text_color(cx.theme().foreground)
                            .child(instance.name().to_owned()),
                    ),
                )
            })
            .child(arrow)
    }
}

impl RootView {
    fn title_hover_changed(&mut self, over: &bool, _: &mut Window, _: &mut Context<'_, Self>) {
        if !over {
            self.home.titles.hover = None;
            self.home.titles.confirmed = false;
        }
    }

    fn arm_titles(&mut self, cx: &mut Context<'_, Self>) {
        let titles = &mut self.home.titles;
        if titles.open
            || titles.confirmed
            || titles.hover.is_some()
            || self.instances.entries().nth(1).is_none()
        {
            return;
        }
        let delay = cx.background_executor().timer(TITLE_HOVER_DELAY);
        titles.hover = Some(cx.spawn(async move |view, cx| {
            delay.await;
            axlauncher_expected_discard::discard_expected(
                view.update(cx, Self::open_titles),
                axlauncher_expected_discard::DiscardReason::EntityGone,
            );
        }));
    }

    fn open_titles(&mut self, cx: &mut Context<'_, Self>) {
        self.home.titles.hover = None;
        if !self.home_page_is_open() {
            return;
        }
        let titles = &mut self.home.titles;
        if !titles.open && !titles.confirmed && self.instances.entries().nth(1).is_some() {
            titles.start_name = self
                .instances
                .selected()
                .map_or("", Instance::name)
                .to_owned();
            titles.open = true;
            cx.notify();
        }
    }

    pub(super) fn instance_picker(
        &self,
        instance: &Instance,
        placement: Placement,
        cx: &Context<'_, Self>,
    ) -> AnyElement {
        let trigger = placement.trigger(instance, cx);
        let root = cx.weak_entity();
        let dropdown = quiet_dropdown(trigger, Anchor::TopLeft, false, move |menu, window, cx| {
            Self::open_picker(&root, menu, window, cx)
        });
        let Placement::Hero(size, reveal) = placement else {
            return h_flex().min_w_0().child(dropdown).into_any_element();
        };
        h_flex()
            .min_w_0()
            .gap(TITLE_GUTTER)
            .child(
                div()
                    .id("home-title-name")
                    .debug_selector(|| "home-instance-name".into())
                    .min_w_0()
                    .truncate()
                    .text_size(size)
                    .line_height(size * 1.2)
                    .font_weight(FontWeight::EXTRA_BOLD)
                    .text_color(cx.theme().foreground)
                    .cursor_pointer()
                    .opacity(f32::from(!self.home.titles.open))
                    .child(instance.name().to_owned())
                    .on_hover(cx.listener(Self::title_hover_changed))
                    .on_mouse_move(cx.listener(|view, _, _, cx| view.arm_titles(cx))),
            )
            .child(
                div()
                    .size(TITLE_ARROW)
                    .flex_shrink_0()
                    .opacity(1. - reveal)
                    .when(reveal < 1., |slot| slot.child(dropdown)),
            )
            .into_any_element()
    }

    fn open_picker(
        root: &WeakEntity<Self>,
        menu: QuietMenu,
        window: &mut Window,
        cx: &mut Context<'_, QuietMenu>,
    ) -> QuietMenu {
        let Some(view) = root.upgrade() else {
            return menu;
        };
        let mut menu = if view.read(cx).instances.entries().count() > 6 {
            menu.searchable(tr(cx, "library.search"), window, cx)
        } else {
            menu
        };
        let panel = view.read(cx);
        let width = px(356.).min(window.viewport_size().width - px(32.));
        let height = px(400.).min(window.viewport_size().height * 0.6);
        menu = menu
            .min_w(width)
            .max_w(width)
            .max_h(height)
            .scrollable(true);
        for entry in panel.instances.entries() {
            menu = menu.item(panel.picker_item(entry, root.clone(), cx));
        }
        menu
    }

    fn picker_item(&self, entry: &Instance, owner: WeakEntity<Self>, cx: &App) -> QuietMenuItem {
        let path = entry.location().directory().to_owned();
        QuietMenuItem::new(entry.name().to_owned())
            .id(ElementId::Name(
                format!("home-choice:{}", path.display()).into(),
            ))
            .artwork(Self::instance_picker_art(owner.clone(), entry))
            .subtitle(version_text(entry, cx))
            .checked(self.instances.is_selected(&path))
            .on_click(Self::tile_handler(owner, move |view, _, cx| {
                view.close_titles(cx);
                view.choose_title(path.clone(), 0, cx)
            }))
    }
}
