// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! One instance switcher for the cover and the pinned bar.
use axlauncher_core::desktop::instance_model::Instance;
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, Anchor, AnyElement, App, Button, ButtonVariants, Context, DesignIcon, ElementId,
    FontWeight, Icon, Pixels, QuietMenu, QuietMenuItem, WeakEntity, Window, div, h_flex, px,
    quiet_dropdown,
};

use super::{RootView, recent::version_text};
use crate::i18n::tr;

pub(super) enum Placement {
    Hero(Pixels),
    Pinned,
}

impl Placement {
    fn trigger(self, instance: &Instance, name: axlauncher_ui::Div, cx: &App) -> Button {
        let (id, size, weight, side, glyph, gap) = match self {
            Self::Hero(size) => (
                "home-instance-picker",
                size,
                FontWeight::EXTRA_BOLD,
                44.,
                28.,
                16.,
            ),
            Self::Pinned => (
                "home-pinned-picker",
                px(18.),
                FontWeight::BOLD,
                28.,
                18.,
                8.,
            ),
        };
        let name = name
            .debug_selector(|| "home-instance-name".into())
            .min_w_0()
            .truncate()
            .text_size(size)
            .line_height(size * 1.2)
            .font_weight(weight)
            .text_color(cx.theme().foreground)
            .child(instance.name().to_owned());
        let hero = matches!(self, Self::Hero(_));
        let fill = axlauncher_ui::SurfaceLevels::current(cx).card;
        let arrow = h_flex()
            .debug_selector(|| "home-instance-arrow".into())
            .size(px(side))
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
            .h((size * 1.2).max(px(side)) + px(if hero { 12. } else { 0. }))
            .min_w_0()
            .max_w_full()
            .p_0()
            .when(hero, |button| button.pl(px(14.)).pr(px(8.)))
            .rounded(px(if hero { 16. } else { 12. }))
            .child(h_flex().min_w_0().gap(px(gap)).child(name).child(arrow))
    }
}

impl RootView {
    pub(super) fn instance_picker(
        &self,
        instance: &Instance,
        placement: Placement,
        cx: &Context<'_, Self>,
    ) -> AnyElement {
        let hero = matches!(placement, Placement::Hero(_));
        let name = match placement {
            Placement::Hero(size) => div()
                .max_w(size * super::TITLE_WIDTH_EM)
                .cursor_pointer()
                .on_mouse_move(cx.listener(|view, _, _, cx| view.open_titles(cx))),
            Placement::Pinned => div(),
        };
        let trigger = placement.trigger(instance, name, cx);
        let root = cx.weak_entity();
        let dropdown = quiet_dropdown(trigger, Anchor::TopLeft, false, move |menu, window, cx| {
            Self::open_picker(&root, menu, window, cx)
        });
        h_flex()
            .min_w_0()
            .when(hero, |row| row.ml(px(-14.)).mt(px(-6.)))
            .child(dropdown)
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
                view.select_instance(path.clone(), cx)
            }))
    }
}
