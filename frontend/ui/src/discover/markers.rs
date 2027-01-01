use std::time::Duration;

use gpui_kit::base::{Transition, transition};

use crate::discover_card::{CARD_META, MARKER_HEIGHT, META_ICON, PILL_INSET};
use crate::{
    AnyElement, App, CatalogMark, Div, Icon, IconName, Img, InteractiveElement, IntoElement,
    ObjectFit, Palette, ParentElement, SharedString, Styled, StyledImage, div, h_flex, px, rgb,
    tokens,
};
use crate::{Button, ElementId, Pixels, RenderOnce, StatefulInteractiveElement as _, Task, Window};

const LABEL_SIZE: Pixels = px(11.5);
const HOVER_DELAY: Duration = Duration::from_millis(140);
const MARK_WIDTH: Pixels = px(24.);

pub fn card_status(label: impl Into<SharedString>, cx: &App) -> Div {
    let colors = Palette::current(cx).colors();
    let accent = rgb(colors.teal);
    h_flex()
        .h(MARKER_HEIGHT)
        .flex_shrink_0()
        .px(PILL_INSET)
        .gap_1()
        .rounded_full()
        .bg(crate::rgba(colors.teal_fill))
        .text_size(LABEL_SIZE)
        .font_weight(tokens::SELECT_WEIGHT)
        .text_color(accent)
        .child(
            Icon::new(IconName::Check)
                .size(META_ICON)
                .text_color(accent),
        )
        .child(label.into())
}

pub fn installed_content_button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    cx: &App,
) -> Button {
    let colors = Palette::current(cx).colors();
    let tone = rgb(colors.teal);
    crate::secondary_button(id, false, cx)
        .status()
        .bg(crate::rgba(colors.teal_fill))
        .border_0()
        .text_color(tone)
        .icon_color(tone)
        .icon(IconName::Check)
        .label(label)
}

pub fn card_stat(icon: impl Into<Icon>, value: impl Into<SharedString>, cx: &App) -> Div {
    h_flex()
        .min_w_0()
        .gap_1()
        .text_size(CARD_META)
        .text_color(crate::DiscoverColors::current(cx).metadata)
        .child(
            icon.into()
                .size(META_ICON)
                .flex_shrink_0()
                .text_color(Palette::current(cx).supporting_icon()),
        )
        .child(div().min_w_0().truncate().child(value.into()))
}

pub fn card_info() -> Div {
    let glass: crate::Hsla = rgb(Palette::Dark.colors().project_cover).into();
    h_flex()
        .min_w_0()
        .h(MARKER_HEIGHT)
        .rounded_full()
        .px(px(5.))
        .bg(glass.opacity(0.58))
        .text_size(LABEL_SIZE)
        .text_color(rgb(Palette::Light.colors().card))
}

pub fn card_info_item(icon: impl IntoElement, label: impl Into<SharedString>) -> impl IntoElement {
    let label = label.into();
    h_flex().id(label.clone()).min_w_0().child(InfoItem {
        icon: icon.into_any_element(),
        label,
    })
}

#[derive(IntoElement)]
struct InfoItem {
    icon: AnyElement,
    label: SharedString,
}

#[derive(Default)]
struct MarkHover {
    expanded: bool,
    pending: Option<Task<()>>,
}

fn change_hover(state: &mut MarkHover, over: bool, cx: &mut crate::Context<'_, MarkHover>) {
    state.pending = None;
    if !over {
        if std::mem::take(&mut state.expanded) {
            cx.notify();
        }
        return;
    }
    let delay = cx.background_executor().timer(HOVER_DELAY);
    state.pending = Some(cx.spawn(async move |weak, cx| {
        delay.await;
        let Ok(()) = weak.update(cx, |state, cx| {
            state.expanded = true;
            cx.notify();
        }) else {
            return;
        };
    }));
}

impl RenderOnce for InfoItem {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let hovered = window.use_keyed_state("mark-hover", cx, |_, _| MarkHover::default());
        let amount = transition(
            "mark-reveal",
            f32::from(hovered.read(cx).expanded),
            Transition::new(crate::motion::SWAP_DURATION).easing(crate::motion::DECELERATE_MIN),
            window,
            cx,
        );
        let icon = h_flex()
            .id("mark-icon")
            .h(MARKER_HEIGHT)
            .w(MARK_WIDTH)
            .justify_center()
            .flex_shrink_0()
            .on_hover(move |over, _, cx| {
                hovered.update(cx, |state, cx| change_hover(state, *over, cx));
            })
            .child(self.icon);
        let label = (amount > 0.).then(|| {
            let run = window.text_style().to_run(self.label.len());
            let line =
                window
                    .text_system()
                    .shape_line(self.label.clone(), LABEL_SIZE, &[run], None);
            let width = line.width.ceil() + px(5.);
            h_flex()
                .min_w_0()
                .w(width * amount)
                .justify_end()
                .truncate()
                .opacity(amount)
                .child(div().w(width).pl(px(5.)).flex_shrink_0().child(self.label))
        });
        h_flex().min_w_0().children(label).child(icon)
    }
}

pub fn card_loader_mark(mark: crate::LoaderMark) -> Img {
    crate::img(mark.image(Palette::Dark))
        .size(META_ICON)
        .flex_shrink_0()
        .object_fit(ObjectFit::Contain)
}

pub fn card_source_mark(mark: CatalogMark, cx: &App) -> AnyElement {
    let icon = match mark {
        CatalogMark::Modrinth => {
            Icon::default().data(include_bytes!("../../assets/catalog/modrinth.svg"))
        }
        CatalogMark::CurseForge => {
            Icon::default().data(include_bytes!("../../assets/catalog/curseforge.svg"))
        }
        CatalogMark::BbsMc | CatalogMark::Aggregate => return mark.render(cx),
    };
    icon.size(META_ICON).into_any_element()
}

pub fn card_info_separator() -> Div {
    let white: crate::Hsla = rgb(Palette::Light.colors().card).into();
    div().w_px().h_3().flex_shrink_0().bg(white.opacity(0.4))
}

#[cfg(all(test, feature = "test-support"))]
#[path = "../../../../tests/frontend/ui/src/discover/markers.rs"]
mod tests;
