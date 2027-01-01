// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use gpui_kit::component::{Sizable as _, progress::ProgressCircle, spinner::Spinner};
use gpui_kit::prelude::FluentBuilder;

use super::layout::{AccountSlot, TitleAccount};
use super::{NavigationFrame, layout::title_reveal};
use crate::gpui::{ContentMask, RenderOnce, canvas, fill};
use crate::prelude::*;
use crate::{
    ActiveTheme, App, DesignIcon, Div, Icon, IntoElement, Palette, Pixels, Role, SharedString, div,
    h_flex, px, rgb, tokens,
};
use crate::{AnyElement, Window, percentage};

pub(super) const TOOL_HEIGHT: Pixels = px(34.);
const PILL_RING: Pixels = px(30.);
const PILL_RADIUS: Pixels = px(12.);
const PILL_START: Pixels = px(10.);
const PILL_END: Pixels = px(8.);
const PILL_GAP: Pixels = px(8.);
const PILL_NAME_MAX: Pixels = px(190.);
const PILL_ICON: Pixels = px(18.);
const PILL_NAME_TEXT: Pixels = px(13.);
const PILL_SPEED_TEXT: Pixels = px(12.);
const PILL_LINE: Pixels = px(20.);
const COUNT_SIZE: Pixels = px(20.);
const COUNT_TEXT: Pixels = px(12.);
const COUNT_LIMIT: usize = 99;
const CAPSULE_START: Pixels = px(4.);
const CAPSULE_END: Pixels = px(10.);
const CAPSULE_AVATAR: Pixels = px(28.);
const CAPSULE_NAME_MAX: Pixels = px(140.);
const CAPSULE_CHEVRON: Pixels = px(14.);

impl TitleAccount {
    pub const AVATAR_RADIUS: Pixels = px(14.);

    pub fn player(name: &str, window: &Window) -> Self {
        let text = name_width(name.to_owned().into(), window).min(CAPSULE_NAME_MAX);
        Self {
            width: text
                + CAPSULE_START
                + CAPSULE_END
                + CAPSULE_AVATAR
                + CAPSULE_CHEVRON
                + PILL_GAP * 2.,
            requires_label: false,
        }
    }

    pub fn choose(label: &'static str, window: &Window) -> Self {
        Self {
            requires_label: true,
            ..Self::player(label, window)
        }
    }

    pub fn add(label: &'static str, inset: Pixels, window: &Window) -> Self {
        Self {
            width: name_width(label.into(), window) + inset,
            requires_label: true,
        }
    }
}

fn name_width(name: SharedString, window: &Window) -> Pixels {
    let mut style = window.text_style();
    style.font_weight = tokens::SELECT_WEIGHT;
    let run = style.to_run(name.len());
    window
        .text_system()
        .shape_line(name, tokens::CONTROL_TEXT, &[run], None)
        .width
        .ceil()
}

impl AccountSlot {
    fn width(self) -> Pixels {
        tokens::CONTROL_HEIGHT + (self.action.width - tokens::CONTROL_HEIGHT) * self.reveal
    }

    fn fit(&mut self, available: Pixels, window: &mut Window, cx: &mut App) -> Pixels {
        let expand =
            self.action.requires_label || (!self.avatar_only && self.action.width <= available);
        self.reveal = title_reveal("title-account-expansion", expand, window, cx);
        (self.width() + tokens::NAV_TITLE_TOOL_GAP) * self.presence
    }
}

impl NavigationFrame {
    pub(super) fn fit_account(
        &mut self,
        space: Pixels,
        window: &mut Window,
        cx: &mut App,
    ) -> Pixels {
        self.account.fit(space, window, cx)
    }

    pub fn prepare_account(
        &mut self,
        account: Option<TitleAccount>,
        avatar_only: bool,
        window: &mut Window,
        cx: &mut App,
    ) {
        let visible = account.is_some_and(|action| !avatar_only || !action.requires_label);
        self.account = AccountSlot {
            action: account.unwrap_or_default(),
            visible,
            avatar_only,
            presence: title_reveal("title-account-presence", visible, window, cx),
            reveal: 1.,
        };
        if !self.shows_top_menu() {
            self.fit_account(window.viewport_size().width, window, cx);
        }
    }

    pub fn account_control(self, build: impl FnOnce() -> Option<AnyElement>) -> Option<AnyElement> {
        let slot = self.account;
        if slot.presence <= 0. {
            return None;
        }
        let control = build()?;
        let row = super::layout::revealing_row(slot.presence)
            .debug_selector(|| "title-account-slot".into())
            .relative()
            .flex_shrink_0()
            .justify_end()
            .w(slot.width() * slot.presence)
            .child(control)
            .when(!slot.visible, |row| {
                row.child(div().absolute().inset_0().occlude())
            });
        Some(row.into_any_element())
    }
}

fn download_glyph(shrink: f32) -> Div {
    let side = PILL_ICON + (tokens::DOWNLOAD_RING_ICON - PILL_ICON) * shrink;
    div()
        .size(side)
        .debug_selector(|| "download-glyph".into())
        .child(Icon::new(DesignIcon::ArrowDownToLine).size_full())
}

pub fn title_download_idle(open: bool, shrink: f32, cx: &App) -> Div {
    let colors = &Palette::current(cx).colors().download;
    let highlight = rgb(colors.accent);
    h_flex()
        .size(TOOL_HEIGHT)
        .flex_shrink_0()
        .justify_center()
        .text_color(if open { highlight } else { rgb(colors.ink) })
        .hover(move |style| style.text_color(highlight))
        .child(download_glyph(shrink))
}

fn compact_download(name: SharedString, progress: Option<f32>, shrink: f32, cx: &App) -> Div {
    let colors = &Palette::current(cx).colors().download;
    h_flex()
        .text_color(rgb(colors.ink))
        .size(TOOL_HEIGHT)
        .flex_shrink_0()
        .justify_center()
        .child(
            ProgressCircle::new("title-download-progress")
                .with_size(PILL_RING)
                .color(rgb(colors.accent))
                .accessibility_label(name)
                .loading(progress.is_none())
                .value(progress.unwrap_or_default())
                .child(download_glyph(shrink)),
        )
}

pub fn title_download_active(
    name: impl Into<SharedString>,
    speed: Option<SharedString>,
    count: usize,
    progress: Option<f32>,
    compact_shrink: Option<f32>,
    cx: &App,
) -> Div {
    if let Some(shrink) = compact_shrink {
        return compact_download(name.into(), progress, shrink, cx);
    }
    let colors = &Palette::current(cx).colors().download;
    let indicator = progress.map(|percent| {
        canvas(
            |_, _, _| (),
            move |bounds, _, window, _| {
                let mut mask = ContentMask { bounds };
                mask.bounds.size.width *= (percent / 100.).clamp(0., 1.);
                let highlight = fill(bounds, rgb(colors.fill)).corner_radii(PILL_RADIUS);
                window.with_content_mask(Some(mask), |window| window.paint_quad(highlight));
            },
        )
        .absolute()
        .inset_0()
    });
    let content = h_flex()
        .relative()
        .h_full()
        .pl(PILL_START)
        .pr(PILL_END)
        .gap(PILL_GAP)
        .child(
            Spinner::new()
                .with_size(PILL_ICON)
                .color(rgb(colors.ink).into()),
        )
        .child(
            div()
                .max_w(PILL_NAME_MAX)
                .truncate()
                .text_size(PILL_NAME_TEXT)
                .line_height(PILL_LINE)
                .font_weight(crate::FontWeight::SEMIBOLD)
                .text_color(rgb(colors.ink))
                .child(name.into()),
        )
        .children(speed.map(|speed| {
            div()
                .flex_shrink_0()
                .text_size(PILL_SPEED_TEXT)
                .line_height(PILL_LINE)
                .font_weight(crate::FontWeight::MEDIUM)
                .text_color(rgb(colors.speed))
                .child(speed)
        }))
        .child(title_count_badge(count, cx));
    div()
        .relative()
        .h(TOOL_HEIGHT)
        .flex_shrink_0()
        .rounded(PILL_RADIUS)
        .bg(rgb(colors.track))
        .children(indicator)
        .child(content)
}

pub fn title_count_badge(count: usize, cx: &App) -> Div {
    let colors = &Palette::current(cx).colors().download;
    h_flex()
        .h(COUNT_SIZE)
        .min_w(COUNT_SIZE)
        .px_1()
        .flex_shrink_0()
        .justify_center()
        .rounded_full()
        .bg(rgb(colors.badge))
        .text_size(COUNT_TEXT)
        .font_weight(crate::FontWeight::BOLD)
        .text_color(rgb(colors.count))
        .child(count.min(COUNT_LIMIT).to_string())
}

pub fn title_account_capsule(
    avatar: AnyElement,
    name: String,
    current: bool,
    open: bool,
    frame: NavigationFrame,
) -> AnyElement {
    AccountCapsule {
        avatar,
        name,
        current,
        open,
        slot: frame.account,
    }
    .into_any_element()
}

#[derive(gpui_kit::IntoElement)]
struct AccountCapsule {
    avatar: AnyElement,
    name: String,
    current: bool,
    open: bool,
    slot: AccountSlot,
}

impl RenderOnce for AccountCapsule {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let hovered = window.use_keyed_state("title-account-hover", cx, |_, _| false);
        let focus = window
            .use_keyed_state("title-account-focus", cx, |_, cx| {
                cx.focus_handle().tab_stop(true)
            })
            .read(cx)
            .clone();
        let focused = focus.contains_focused(window, cx) && window.last_input_was_keyboard();
        let over = *hovered.read(cx);
        let hover = title_reveal("title-account-tint", over, window, cx);
        let open = title_reveal("title-account-open", self.open, window, cx);
        let active = title_reveal(
            "title-account-active",
            self.current || self.open,
            window,
            cx,
        );
        let colors = Palette::current(cx).colors();
        let theme = cx.theme();
        let reveal = self.slot.reveal;
        let inset = (tokens::CONTROL_HEIGHT - CAPSULE_AVATAR) / 2.;
        h_flex()
            .id("account-capsule")
            .debug_selector(|| "account-capsule".into())
            .role(Role::Button)
            .aria_label(self.name.clone())
            .track_focus(&focus)
            .cursor_pointer()
            .on_hover(move |over, _, cx| hovered.write(cx, *over))
            .h(tokens::CONTROL_HEIGHT)
            .w(self.slot.width())
            .pl(inset + (CAPSULE_START - inset) * reveal)
            .pr(inset + (CAPSULE_END - inset) * reveal)
            .gap(PILL_GAP * reveal)
            .flex_shrink_0()
            .rounded_full()
            .bg(if theme.is_dark() {
                crate::library::chrome_fill(hover.max(active))
            } else {
                theme
                    .secondary
                    .blend(theme.secondary_hover.opacity(hover.max(active)))
            })
            .when(focused, |row| {
                row.shadow(crate::surfaces::focus_shadows(cx))
            })
            .child(
                h_flex()
                    .size(CAPSULE_AVATAR)
                    .flex_shrink_0()
                    .justify_center()
                    .overflow_hidden()
                    .rounded(TitleAccount::AVATAR_RADIUS)
                    .bg(rgb(colors.menu_picker_well))
                    .text_color(theme.muted_foreground)
                    .child(self.avatar),
            )
            .when(reveal > 0., |row| {
                row.child(account_name(self.name, reveal, open, cx))
            })
    }
}

fn account_name(name: String, reveal: f32, open: f32, cx: &App) -> Div {
    super::layout::revealing_row(reveal)
        .flex_1()
        .gap(PILL_GAP)
        .child(
            div()
                .debug_selector(|| "title-account-name".into())
                .max_w(CAPSULE_NAME_MAX)
                .flex_shrink_0()
                .truncate()
                .text_size(tokens::CONTROL_TEXT)
                .line_height(PILL_LINE)
                .font_weight(tokens::SELECT_WEIGHT)
                .text_color(cx.theme().foreground)
                .child(name),
        )
        .child(
            Icon::new(DesignIcon::ChevronDown)
                .size(CAPSULE_CHEVRON)
                .flex_shrink_0()
                .rotate(percentage(open * 0.5))
                .text_color(rgb(if cx.theme().is_dark() {
                    Palette::Dark.colors().auxiliary_icon
                } else {
                    Palette::Light.colors().icon_button_foreground
                })),
        )
}

#[cfg(test)]
#[path = "../../../../tests/frontend/ui/src/shell/title_tools.rs"]
mod tests;
