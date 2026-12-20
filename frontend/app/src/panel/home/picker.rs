// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! One instance switcher for the cover and the pinned bar.
use axlauncher_core::desktop::instance_model::Instance;
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, Anchor, AnyElement, Button, ButtonVariants, Context, DesignIcon, ElementId,
    FontWeight, Icon, Pixels, QuietMenu, QuietMenuItem, Window, div, h_flex, px, quiet_dropdown,
};

use super::{RootView, recent::version_text};
use crate::i18n::tr;

pub(super) enum Placement {
    Hero(Pixels),
    Pinned,
}

impl Placement {
    fn trigger(self, instance: &Instance, cx: &axlauncher_ui::App) -> Button {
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
        let name = div()
            .debug_selector(|| "home-instance-name".into())
            .min_w_0()
            .truncate()
            .text_size(size)
            .line_height(size * 1.2)
            .font_weight(weight)
            .text_color(cx.theme().foreground)
            .child(instance.name().to_owned());
        let arrow = h_flex()
            .debug_selector(|| "home-instance-arrow".into())
            .size(px(side))
            .flex_shrink_0()
            .justify_center()
            .rounded_full()
            .bg(cx.theme().foreground.opacity(0.12))
            .border_1()
            .border_color(cx.theme().border)
            .child(
                Icon::new(DesignIcon::ChevronDown)
                    .size(px(glyph))
                    .text_color(cx.theme().foreground),
            );
        Button::new(id)
            .ghost()
            .accessibility_label(format!(
                "{} · {}",
                tr(cx, "home.switch-instance"),
                instance.name()
            ))
            .debug_selector(move || id.into())
            .h((size * 1.2).max(px(side)))
            .min_w_0()
            .max_w_full()
            .p_0()
            .rounded(px(12.))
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
        let trigger = placement.trigger(instance, cx);
        let root = cx.weak_entity();
        let dropdown = quiet_dropdown(trigger, Anchor::TopLeft, false, move |menu, window, cx| {
            Self::open_picker(&root, menu, window, cx)
        });
        h_flex().min_w_0().child(dropdown).into_any_element()
    }

    fn open_picker(
        root: &axlauncher_ui::WeakEntity<Self>,
        menu: QuietMenu,
        window: &mut Window,
        cx: &mut Context<'_, QuietMenu>,
    ) -> QuietMenu {
        let Some(view) = root.upgrade() else {
            return menu;
        };
        let menu = if view.read(cx).instances.entries().count() > 6 {
            menu.searchable(tr(cx, "library.search"), window, cx)
        } else {
            menu
        };
        view.update(cx, |panel, cx| panel.picker_menu(menu, window, cx))
    }

    fn picker_menu(
        &self,
        mut menu: QuietMenu,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> QuietMenu {
        let width = px(356.).min(window.viewport_size().width - px(32.));
        let height = px(400.).min(window.viewport_size().height * 0.6);
        menu = menu
            .min_w(width)
            .max_w(width)
            .max_h(height)
            .scrollable(true);
        for entry in self.instances.entries() {
            menu = menu.item(self.picker_item(entry, window, cx));
        }
        menu
    }

    fn picker_item(
        &self,
        entry: &Instance,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> QuietMenuItem {
        let path = entry.location().directory().to_owned();
        let owner = cx.weak_entity();
        QuietMenuItem::new(entry.name().to_owned())
            .id(ElementId::Name(
                format!("home-choice:{}", path.display()).into(),
            ))
            .artwork(self.instance_picker_art(entry, window, cx))
            .subtitle(version_text(entry, cx))
            .checked(self.instances.is_selected(&path))
            .on_click(Self::tile_handler(owner, move |view, _, cx| {
                view.select_instance(path.clone(), cx)
            }))
    }
}
