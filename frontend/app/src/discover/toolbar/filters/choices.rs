use std::rc::Rc;

use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, Anchor, AnyElement, App, Button, ButtonVariants, CheckboxState, Context,
    DesignIcon, DismissEvent, Div, ElementId, EventEmitter, FocusHandle, Focusable, Icon,
    IntoElement, LoaderMark, Render, SurfaceLevels, Window, div, h_flex, loader_mark, px,
    quiet_checkbox, quiet_view_popover, title_popup, v_flex,
};

use super::{
    CAPTION_TEXT, CONTROL_HEIGHT, CONTROL_TEXT, LOADERS, ProjectKind, TAGS, available_tags,
    loader_label, tr,
};

#[derive(Clone, Copy)]
pub(super) enum Choices {
    Loader(Option<&'static str>),
    Tags(ProjectKind, [bool; TAGS.len()]),
}

pub(super) enum Change {
    Loader(Option<&'static str>),
    Tag(usize, bool),
}

pub(super) struct ChoiceMenu {
    change: Rc<dyn Fn(&Change, &mut Window, &mut App)>,
    choices: Choices,
    focus: FocusHandle,
}

impl Focusable for ChoiceMenu {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl EventEmitter<DismissEvent> for ChoiceMenu {}

impl ChoiceMenu {
    pub(super) fn popup(
        id: &'static str,
        button: Button,
        choices: Choices,
        change: impl Fn(&Change, &mut Window, &mut App) + 'static,
    ) -> AnyElement {
        let change = Rc::new(change);
        quiet_view_popover(
            id,
            Anchor::TopLeft,
            move |_, _| button.into_any_element(),
            move |_, cx| {
                cx.new(|cx| Self {
                    change: change.clone(),
                    choices,
                    focus: cx.focus_handle(),
                })
            },
        )
    }

    fn loaders(&self, selected: Option<&str>, cx: &Context<'_, Self>) -> Div {
        let rows = std::iter::once(None)
            .chain(LOADERS.map(Some))
            .map(|loader| Self::loader_row(loader, selected == loader, cx));
        menu_surface(cx)
            .children(rows)
            .child(hint("discover.filter.loader-hint", cx))
    }

    fn loader_row(loader: Option<&'static str>, selected: bool, cx: &Context<'_, Self>) -> Button {
        let label = loader.map_or_else(|| tr(cx, "library.loaders"), loader_label);
        let id = loader.unwrap_or("discover-any-loader");
        let icon = loader.map(|name| loader_icon(name, cx));
        choice(id, label, icon, selected, cx)
            .debug_selector(move || format!("discover-loader-{id}"))
            .on_click(cx.listener(move |menu, _, window, cx| {
                (menu.change)(&Change::Loader(loader), window, cx);
                cx.emit(DismissEvent);
            }))
    }

    fn change_tag(
        &mut self,
        index: usize,
        checked: bool,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if let Choices::Tags(_, selected) = &mut self.choices {
            selected[index] = checked;
            (self.change)(&Change::Tag(index, checked), window, cx);
            cx.notify();
        }
    }

    fn tags(
        &self,
        kind: ProjectKind,
        selected: [bool; TAGS.len()],
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Div {
        let height = (window.viewport_size().height * 0.55).min(px(340.));
        let rows = available_tags(kind).map(|(index, (slug, key))| {
            self.tag_row(index, slug, key, selected[index], window, cx)
        });
        let list = v_flex()
            .id("discover-tag-list")
            .max_h(height)
            .overflow_y_scroll()
            .children(rows);
        menu_surface(cx).child(list)
    }

    fn tag_row(
        &self,
        index: usize,
        slug: &str,
        key: &'static str,
        selected: bool,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let state = if selected {
            CheckboxState::Checked
        } else {
            CheckboxState::Unchecked
        };
        let change = cx.listener(move |menu, state: &CheckboxState, window, cx| {
            menu.change_tag(index, *state == CheckboxState::Checked, window, cx);
        });
        let id = ElementId::Name(format!("discover-tag-{slug}").into());
        let label = tr(cx, key);
        let row = quiet_checkbox(id, label, state, false, window, cx)
            .w_full()
            .flex_shrink_0()
            .h(CONTROL_HEIGHT)
            .rounded(px(8.))
            .px_2()
            .text_size(CONTROL_TEXT)
            .on_change(move |state, _, window, cx| change(&state, window, cx));
        let row = if selected {
            row.bg(SurfaceLevels::current(cx).plate)
        } else {
            row
        };
        let hover = cx.theme().secondary_hover;
        row.hover(move |style| style.bg(hover)).into_any_element()
    }
}

impl Render for ChoiceMenu {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let menu = match self.choices {
            Choices::Loader(selected) => self.loaders(selected, cx),
            Choices::Tags(kind, selected) => self.tags(kind, selected, window, cx),
        };
        menu.track_focus(&self.focus)
    }
}

fn loader_icon(name: &str, cx: &App) -> AnyElement {
    match LoaderMark::for_kind(name) {
        Some(mark) => loader_mark(mark, px(16.), cx).into_any_element(),
        None => Icon::new(DesignIcon::Puzzle)
            .size(px(16.))
            .into_any_element(),
    }
}

pub(super) fn menu_surface(cx: &App) -> Div {
    title_popup(px(224.), cx).p(px(6.)).gap_0().rounded(px(14.))
}

pub(super) fn hint(key: &'static str, cx: &App) -> Div {
    div()
        .mt_1()
        .p_2()
        .rounded(px(8.))
        .text_size(CAPTION_TEXT)
        .text_color(cx.theme().muted_foreground)
        .bg(SurfaceLevels::current(cx).plate)
        .child(tr(cx, key))
}

pub(super) fn choice(
    id: impl Into<ElementId>,
    label: &str,
    icon: Option<AnyElement>,
    selected: bool,
    cx: &App,
) -> Button {
    let check = selected.then(|| {
        Icon::new(DesignIcon::Check)
            .size(px(16.))
            .text_color(cx.theme().primary)
    });
    Button::new(id)
        .ghost()
        .h(CONTROL_HEIGHT)
        .w_full()
        .px_2()
        .rounded(px(8.))
        .toggled(selected)
        .accessibility_label(label.to_owned())
        .when(selected, |row| row.bg(SurfaceLevels::current(cx).plate))
        .child(
            h_flex()
                .w_full()
                .gap_2()
                .text_size(CONTROL_TEXT)
                .children(icon)
                .child(div().flex_1().min_w_0().truncate().child(label.to_owned()))
                .children(check),
        )
}
