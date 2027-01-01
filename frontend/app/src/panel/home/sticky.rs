// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_core::desktop::instance_model::Instance;
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, App, Context, Div, NavigationLayout, Pixels, div, h_flex, linear_color_stop,
    linear_gradient, px, v_flex,
};

use crate::i18n::{interpolate, tr};
use crate::panel::accounts::{AccountPlacement, account_block};

use super::launch::PINNED;
use super::picker::Placement;
use super::recent::version_text;
use super::{Geometry, RootView};

pub(super) const HEIGHT: Pixels = px(72.);
const REVEAL_START: f32 = 0.55;
const RISE: Pixels = px(14.);

pub(super) fn reveal(progress: f32) -> f32 {
    let t = ((progress - REVEAL_START) / (1. - REVEAL_START)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}

fn cover_opacity(shown: f32, edge: f32) -> f32 {
    shown * (1. - edge) / (1. - shown * edge)
}

impl RootView {
    fn pinned_cover(&self, instance: &Instance, shown: f32, cx: &App) -> Div {
        let (left, right) = NavigationLayout::current(cx).page_top_corners();
        let image = self.instance_cover(instance);
        let base = cx.theme().background;
        let edge = base.opacity(0.94);
        let center = base.opacity(if cx.theme().is_dark() { 0.56 } else { 0.75 });
        let opacity = cover_opacity(shown, edge.a);
        self.track_cover(div(), instance)
            .absolute()
            .inset_0()
            .rounded_tl(left)
            .rounded_tr(right)
            .bg(base.opacity(opacity))
            .debug_selector(|| "home-pinned-cover".into())
            .child(
                image
                    .opacity(opacity)
                    .absolute()
                    .inset_0()
                    .size_full()
                    .min_w_full()
                    .max_w_full()
                    .min_h_full()
                    .max_h_full()
                    .rounded_tl(left)
                    .rounded_tr(right),
            )
            .child(
                h_flex().absolute().inset_0().children(
                    [(edge, center), (center, edge)]
                        .into_iter()
                        .enumerate()
                        .map(|(index, (from, to))| {
                            div()
                                .flex_1()
                                .h_full()
                                .when(index == 0, |v| v.rounded_tl(left))
                                .when(index == 1, |v| v.rounded_tr(right))
                                .bg(linear_gradient(
                                    90.,
                                    linear_color_stop(from.opacity(shown), 0.),
                                    linear_color_stop(to.opacity(shown), 1.),
                                ))
                        }),
                ),
            )
    }

    pub(super) fn home_sticky(
        &self,
        geometry: Geometry,
        progress: f32,
        cx: &mut Context<'_, Self>,
    ) -> Option<Div> {
        let shown = reveal(progress);
        if shown <= 0. {
            return None;
        }
        let layout = NavigationLayout::current(cx);
        let (left, right) = layout.page_top_corners();
        let Some(instance) = self.instances.selected() else {
            return Some(
                h_flex()
                    .absolute()
                    .top_0()
                    .left_0()
                    .right_0()
                    .h(HEIGHT)
                    .rounded_t(right)
                    .bg(cx.theme().background)
                    .px(geometry.inset)
                    .justify_end()
                    .children(account_block(&self.accounts, AccountPlacement::Pinned, cx))
                    .occlude(),
            );
        };
        let rise = -RISE * (1. - shown);
        let identity = self.pinned_identity(instance, cx).opacity(shown);
        let actions = h_flex()
            .opacity(shown)
            .flex_shrink_0()
            .gap_5()
            .children(account_block(&self.accounts, AccountPlacement::Pinned, cx))
            .child(div().w_px().h(px(28.)).bg(cx.theme().border))
            .child(self.home_launch_button(instance, PINNED, cx));
        Some(
            h_flex()
                .absolute()
                .left_0()
                .right_0()
                .top_0()
                .h(HEIGHT)
                .rounded_tl(left)
                .rounded_tr(right)
                .px(geometry.inset)
                .gap_6()
                .border_b_1()
                .border_color(cx.theme().border.opacity(shown))
                .occlude()
                .child(self.pinned_cover(instance, shown, cx))
                .child(identity.relative().top(rise))
                .child(actions.relative().top(rise)),
        )
    }
}

fn summary(instance: &Instance, cx: &App) -> String {
    let hours = (instance.play_history().0 / 3600).to_string();
    let launches = instance.play_sessions().to_string();
    let played = interpolate(tr(cx, "home.pinned.played"), &[("hours", &hours)]);
    let launched = interpolate(tr(cx, "home.pinned.launches"), &[("count", &launches)]);
    format!("{}  ·  {played}  ·  {launched}", version_text(instance, cx))
}

#[cfg(test)]
#[path = "../../../../../tests/frontend/app/src/panel/home/sticky.rs"]
mod tests;

impl RootView {
    fn pinned_identity(&self, instance: &Instance, cx: &mut Context<'_, Self>) -> Div {
        h_flex()
            .min_w_0()
            .flex_1()
            .gap_3()
            .child(self.instance_icon(instance, false, cx).size(px(40.)))
            .child(
                v_flex()
                    .min_w_0()
                    .flex_1()
                    .child(self.instance_picker(instance, Placement::Pinned, cx))
                    .child(
                        div()
                            .truncate()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child(summary(instance, cx)),
                    ),
            )
    }
}
