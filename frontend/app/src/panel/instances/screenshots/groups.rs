// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Group membership only changes launcher preferences. Image files stay in place.
use super::{Request, Screenshots, filters};
use crate::i18n::{interpolate, tr};
use axlauncher_core::desktop::settings::ScreenshotGroupEdit as Edit;
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, Anchor, AnyElement, App, ConfirmationKind, Context, DesignIcon, DialogFooter,
    Disableable, Div, Entity, Focusable, InputState, QuietMenuItem, WeakEntity, Window, WindowExt,
    div, h_flex,
    library::{Tone, button},
    open_quiet_confirmation, open_quiet_dialog, primary_button, px, quiet_dropdown,
    secondary_button, text_input,
};
use std::{cell::Cell, collections::BTreeSet, rc::Rc};

struct GroupEditor {
    input: Entity<InputState>,
    form: GroupForm,
    error: Cell<Option<&'static str>>,
}

enum GroupForm {
    Create(BTreeSet<String>),
    Rename(String),
}

impl Screenshots {
    fn group_names(&self) -> Vec<String> {
        self.settings
            .iter()
            .flat_map(|s| s.screenshot_group_names().map(str::to_owned))
            .collect()
    }

    pub(super) fn group_bar(&self, cx: &Context<'_, Self>) -> Div {
        let active = self.group.clone();
        let mut options = vec![(None, tr(cx, "screenshots.groups").to_owned())];
        options.extend(
            self.group_names()
                .into_iter()
                .map(|name| (Some(name.clone()), name)),
        );
        let picker = filters::menu(
            "screenshots-groups",
            DesignIcon::Folder,
            active.clone(),
            options,
            cx.listener(|view, group, _, cx| {
                view.group.clone_from(group);
                view.filter_screenshots(cx);
            }),
            cx,
        );
        let readonly = !self.writable;
        let new = button("screenshots-new-group", Tone::Normal, cx)
            .debug_selector(|| "screenshots-new-group".into())
            .icon(DesignIcon::Plus)
            .accessibility_label(tr(cx, "screenshots.new-group"))
            .tooltip(tr(cx, "screenshots.new-group"))
            .disabled(readonly)
            .on_click(cx.listener(|view, _, window, cx| view.new_group(window, cx)));
        let label = active.clone().unwrap_or_default();
        h_flex()
            .debug_selector(move || format!("screenshots-active:{label}"))
            .min_w_0()
            .gap_1()
            .child(picker)
            .child(new)
            .when_some(active, |bar, name| {
                let rename = button("screenshots-rename-group", Tone::Plain, cx)
                    .debug_selector(|| "screenshots-rename-group".into())
                    .icon(DesignIcon::Pencil)
                    .tooltip(tr(cx, "screenshots.rename-group"))
                    .accessibility_label(tr(cx, "screenshots.rename-group"))
                    .disabled(readonly)
                    .on_click(cx.listener(|view, _, window, cx| view.rename_group(window, cx)));
                bar.child(rename)
                    .child(self.delete_group_button(name, readonly, cx))
            })
    }

    fn delete_group_button(
        &self,
        name: String,
        readonly: bool,
        cx: &Context<'_, Self>,
    ) -> AnyElement {
        let owner = cx.weak_entity();
        button("screenshots-delete-group", Tone::Plain, cx)
            .debug_selector(|| "screenshots-delete-group".into())
            .icon(DesignIcon::Trash)
            .tooltip(tr(cx, "screenshots.delete-group"))
            .accessibility_label(tr(cx, "screenshots.delete-group"))
            .disabled(readonly)
            .on_click(move |_, window, cx| {
                Self::confirm_delete(name.clone(), owner.clone(), window, cx)
            })
            .into_any_element()
    }

    pub(super) fn membership_menu(&self, cx: &Context<'_, Self>) -> AnyElement {
        let owner = cx.weak_entity();
        let groups = self.group_names();
        let active = self.group.clone();
        let trigger = button("screenshots-add", Tone::Normal, cx)
            .debug_selector(|| "screenshots-add".into())
            .icon(DesignIcon::Folder)
            .accessibility_label(tr(cx, "screenshots.add"))
            .tooltip(tr(cx, "screenshots.add"))
            .disabled(!self.writable);
        quiet_dropdown(trigger, Anchor::BottomRight, false, move |menu, _, cx| {
            let mut menu = menu.scrollable(true).max_h(px(300.));
            let root = owner.clone();
            menu = menu.item(
                QuietMenuItem::new(tr(cx, "screenshots.new-group"))
                    .icon(DesignIcon::Plus)
                    .on_click(move |window, cx| Self::create(&root, window, cx)),
            );
            let menu = Self::with_remove(menu, active.as_deref(), &owner, cx).separator();
            Self::add_items(menu, &groups, active.as_deref(), &owner, cx)
        })
    }

    fn new_group(&self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let input =
            cx.new(|cx| InputState::new(window, cx).placeholder(tr(cx, "screenshots.group-name")));
        Self::show_form(
            input,
            GroupForm::Create(self.selected_keys()),
            cx.weak_entity(),
            window,
            cx,
        );
    }

    fn rename_group(&self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let Some(name) = self.group.clone() else {
            return;
        };
        let input = cx.new(|cx| InputState::new(window, cx).default_value(name.clone()));
        Self::show_form(input, GroupForm::Rename(name), cx.weak_entity(), window, cx);
    }

    fn selected_keys(&self) -> BTreeSet<String> {
        self.selected().iter().map(|shot| shot.key()).collect()
    }

    fn create(root: &WeakEntity<Screenshots>, window: &mut Window, cx: &mut App) {
        root.update(cx, |view, cx| view.new_group(window, cx))
            .unwrap_or_else(Self::closed);
    }

    fn with_remove(
        menu: axlauncher_ui::QuietMenu,
        active: Option<&str>,
        owner: &WeakEntity<Screenshots>,
        cx: &App,
    ) -> axlauncher_ui::QuietMenu {
        match active {
            Some(name) => menu.item(Self::member_item(name, owner.clone(), false, cx)),
            None => menu,
        }
    }

    fn add_items(
        mut menu: axlauncher_ui::QuietMenu,
        groups: &[String],
        active: Option<&str>,
        owner: &WeakEntity<Screenshots>,
        cx: &App,
    ) -> axlauncher_ui::QuietMenu {
        for name in groups.iter().filter(|name| Some(name.as_str()) != active) {
            menu = menu.item(Self::member_item(name, owner.clone(), true, cx));
        }
        menu
    }

    fn member_item(
        name: &str,
        root: WeakEntity<Screenshots>,
        add: bool,
        cx: &App,
    ) -> QuietMenuItem {
        let name = name.to_owned();
        let label = if add {
            interpolate(tr(cx, "screenshots.add-to"), &[("name", &name)])
        } else {
            tr(cx, "screenshots.remove").to_owned()
        };
        let change = if add { Edit::Add } else { Edit::Remove };
        QuietMenuItem::new(label).on_click(move |_, cx| {
            root.update(cx, |view, cx| view.edit_members(change, name.clone(), cx))
                .unwrap_or_else(Self::closed);
        })
    }

    fn edit_members(
        &self,
        change: fn(String, BTreeSet<String>) -> Edit,
        name: String,
        cx: &mut Context<'_, Self>,
    ) {
        let edit = change(name, self.selected_keys());
        cx.emit(Request::EditGroup(edit));
    }

    fn closed(error: impl std::fmt::Display) {
        tracing::debug!(%error,"Gallery closed");
    }

    fn confirm_delete(
        name: String,
        root: WeakEntity<Screenshots>,
        window: &mut Window,
        cx: &mut App,
    ) {
        let text = interpolate(tr(cx, "screenshots.delete-description"), &[("name", &name)]);
        let title = tr(cx, "screenshots.delete-group");
        open_quiet_confirmation(
            window,
            cx,
            ConfirmationKind::Destructive,
            title,
            text,
            (tr(cx, "content-index.cancel"), title),
            move |_, cx| {
                let edit = Edit::Delete(name.clone());
                root.update(cx, |_, cx| cx.emit(Request::EditGroup(edit)))
                    .unwrap_or_else(Self::closed);
            },
        );
    }

    fn show_form(
        input: Entity<InputState>,
        form: GroupForm,
        root: WeakEntity<Screenshots>,
        window: &mut Window,
        cx: &mut App,
    ) {
        let first = Cell::new(true);
        let editor = Rc::new(GroupEditor {
            input,
            form,
            error: Cell::new(None),
        });
        open_quiet_dialog(window, cx, move |dialog, window, cx| {
            Self::focus_form(&first, &editor.form, &editor.input, window, cx);
            let cancel = secondary_button("screenshots-cancel-create", false, cx)
                .label(tr(cx, "content-index.cancel"))
                .on_click(|_, window, cx| window.close_dialog(cx));
            let submit = Self::group_submit(editor.clone(), root.clone(), cx);
            dialog
                .title(tr(
                    cx,
                    match editor.form {
                        GroupForm::Create(_) => "screenshots.new-group",
                        GroupForm::Rename(_) => "screenshots.rename-group",
                    },
                ))
                .child(
                    text_input(&editor.input, false, cx)
                        .aria_label(tr(cx, "screenshots.group-name")),
                )
                .children(editor.error.get().map(|key| Self::form_error(key, cx)))
                .footer(DialogFooter::new().child(cancel).child(submit))
        });
    }

    fn form_error(key: &'static str, cx: &App) -> Div {
        div()
            .debug_selector(move || String::from(key))
            .text_sm()
            .text_color(cx.theme().danger)
            .child(tr(cx, key))
    }

    fn focus_form(
        first: &Cell<bool>,
        form: &GroupForm,
        input: &Entity<InputState>,
        window: &mut Window,
        cx: &mut App,
    ) {
        if !first.replace(false) {
            return;
        }
        let focus = input.read(cx).focus_handle(cx);
        focus.focus(window, cx);
        if matches!(form, GroupForm::Rename(_)) {
            input.update(cx, |input, cx| input.select_all(window, cx));
        }
    }

    fn group_submit(
        editor: Rc<GroupEditor>,
        root: WeakEntity<Screenshots>,
        cx: &App,
    ) -> axlauncher_ui::Button {
        primary_button("screenshots-save-group", false, cx)
            .debug_selector(|| "screenshots-save-group".into())
            .label(tr(
                cx,
                match editor.form {
                    GroupForm::Create(_) => "screenshots.create",
                    GroupForm::Rename(_) => "screenshots.rename",
                },
            ))
            .on_click(move |_, window, cx| {
                root.update(cx, |view, cx| view.submit_group(&editor, window, cx))
                    .unwrap_or_else(Self::closed);
            })
    }

    fn submit_group(
        &self,
        GroupEditor { input, form, error }: &GroupEditor,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let name = input.read(cx).value().trim().to_owned();
        if matches!(form, GroupForm::Rename(old) if *old == name) {
            window.close_dialog(cx);
            return;
        }
        let issue = self.group_name_issue(&name);
        error.set(issue);
        if issue.is_some() {
            let focus = input.read(cx).focus_handle(cx);
            focus.focus(window, cx);
            window.refresh();
            return;
        }
        window.close_dialog(cx);
        let edit = match form {
            GroupForm::Create(keys) => Edit::Create(name, keys.clone()),
            GroupForm::Rename(old) => Edit::Rename {
                from: old.clone(),
                to: name,
            },
        };
        cx.emit(Request::EditGroup(edit));
    }

    fn group_name_issue(&self, name: &str) -> Option<&'static str> {
        if name.is_empty() || name.chars().count() > 64 || name.chars().any(char::is_control) {
            return Some("screenshots.invalid-name");
        }
        self.settings
            .as_ref()?
            .screenshot_members(name)
            .is_some()
            .then_some("screenshots.duplicate-name")
    }
}
