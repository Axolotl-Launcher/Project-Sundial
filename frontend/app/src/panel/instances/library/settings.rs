// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::RootView;
use crate::{
    i18n::tr,
    panel::java::{InstancePicker, memory::MemoryEditor},
};
use axlauncher_core::desktop::{
    instance_model::{Instance, InstanceId},
    instance_queries::{InstanceArt, save_artwork},
};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, App, Button, ButtonVariants, Context, DesignIcon, Disableable, Div, Entity,
    FocusHandle, FontWeight, ScrollableElement, Window, WindowExt, choose_file, div, h_flex,
    library::{self, Tone, button},
    open_quiet_dialog, px, v_flex,
};
use std::{
    cell::{Cell, OnceCell},
    path::Path,
    rc::Rc,
};

impl RootView {
    pub(in crate::panel) fn open_instance_settings(
        &self,
        path: &Path,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let Some(entry) = self.instances.find(path) else {
            return;
        };
        let editor = self.instance_memory_editor(entry, window, cx);
        let root = cx.weak_entity();
        let id = entry.id();
        let path = path.to_owned();
        let owner = Rc::new(OnceCell::<FocusHandle>::new());
        let prompted = Rc::new(Cell::new(false));
        let scope = owner.clone();
        open_quiet_dialog(window, cx, move |dialog, window, cx| {
            let width = px(620.).min(window.viewport_size().width - px(48.));
            let height = (window.viewport_size().height - px(160.)).max(px(140.));
            let memory = editor.as_ref();
            let content = root
                .update(cx, |v, cx| v.settings_body(&path, id, memory, cx))
                .ok()
                .flatten();
            let content = dialog_body(content, scope.get(), &prompted, memory, window, cx);
            let cancel = editor.clone();
            dialog
                .on_ok(|_, _, _| false)
                .on_cancel(move |_, window, cx| allow_close(cancel.as_ref(), window, cx))
                .width(width)
                .close_button(false)
                .title(settings_title(editor.clone(), cx))
                .child(
                    div()
                        .id("instance-settings")
                        .debug_selector(|| "instance-settings".into())
                        .max_h(height)
                        .overflow_y_scrollbar()
                        .py_1()
                        .child(content.px_1().pb_2()),
                )
        });
        if let Some(focus) = window.focused(cx) {
            owner.get_or_init(|| focus);
        }
    }

    fn settings_body(
        &self,
        path: &Path,
        id: InstanceId,
        editor: Option<&Entity<MemoryEditor>>,
        cx: &mut Context<'_, Self>,
    ) -> Option<Div> {
        let entry = self.instances.find(path).filter(|entry| entry.id() == id)?;
        self.library.art.require(entry, InstanceArt::Cover);
        self.library.art.require(entry, InstanceArt::Icon);
        let (cover, badge) = self.library.art.instance_art(entry, false, cx);
        let name = entry.name().to_owned();
        let identity = v_flex()
            .min_w_0()
            .flex_1()
            .gap_1()
            .child(
                div()
                    .id("instance-settings-name")
                    .tooltip(move |window, cx| {
                        axlauncher_ui::quiet_tooltip(name.clone(), window, cx)
                    })
                    .truncate()
                    .text_lg()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(entry.name().to_owned()),
            )
            .child(Self::version_line(entry, cx).children(pack_meta(entry, cx)));
        let dirty = editor.is_some_and(|editor| editor.read(cx).has_changes(cx));
        let head = h_flex()
            .flex_shrink_0()
            .gap_3()
            .child(badge)
            .child(identity)
            .children(self.rename_instance_button(entry, cx).map(|b| {
                self.guard_action(b, dirty, cx)
                    .ghost()
                    .icon(DesignIcon::Pencil)
            }));
        let runtime = self.runtime_settings(entry, cx);
        let loaders = self.installed_loaders(entry, cx);
        let files =
            library::settings_group(tr(cx, "instance-settings.manage"), DesignIcon::Folder, cx)
                .child(self.manage_actions(entry, dirty, cx))
                .children(self.render_instance_export(entry, cx));
        Some(
            v_flex()
                .gap_3()
                .w_full()
                .child(head)
                .children(editor.cloned())
                .child(runtime)
                .children(loaders)
                .child(files)
                .child(self.appearance_controls(entry, cover, cx)),
        )
    }

    fn runtime_settings(&self, entry: &Instance, cx: &Context<'_, Self>) -> Div {
        let isolation = self.instance_isolation_button(entry, cx);
        let readonly = self.settings_readonly();
        let key = if entry.location().minecraft_isolated() == Some(true) {
            "instance-settings.isolated-hint"
        } else {
            "instance-settings.shared-hint"
        };
        library::settings_group(tr(cx, "instance-settings.runtime"), DesignIcon::Cpu, cx)
            .child(InstancePicker::new(self.java.clone(), entry, readonly))
            .children(isolation.map(|button| {
                library::settings_row_with_hint(
                    tr(cx, "settings.paths.game"),
                    tr(cx, key),
                    button
                        .when(readonly, |b| b.disabled(true))
                        .secondary()
                        .icon(DesignIcon::Folder),
                    cx,
                )
            }))
    }

    fn installed_loaders(&self, entry: &Instance, cx: &Context<'_, Self>) -> Option<Div> {
        let game = entry.game()?;
        let adjuncts = game.adjuncts().collect::<Vec<_>>();
        if adjuncts.is_empty() {
            return None;
        }
        let rows = game
            .loader()
            .map(|loader| loader_row(loader.kind(), loader.build()))
            .into_iter()
            .chain(
                adjuncts
                    .iter()
                    .map(|adjunct| loader_row(adjunct.kind(), adjunct.build())),
            );
        Some(
            library::settings_group(tr(cx, "instance-settings.loaders"), DesignIcon::Layers, cx)
                .children(rows),
        )
    }

    fn appearance_controls(&self, entry: &Instance, cover: Div, cx: &Context<'_, Self>) -> Div {
        let mut actions = h_flex().flex_wrap().gap_2();
        let mut errors = Vec::new();
        for kind in [InstanceArt::Cover, InstanceArt::Icon] {
            let (group, error) = self.art_buttons(entry, kind, cx);
            errors.extend(error);
            actions = actions.child(group);
        }
        library::settings_group(
            tr(cx, "instance-settings.appearance"),
            DesignIcon::Image,
            cx,
        )
        .child(cover.h(px(118.)).rounded_b_lg())
        .child(actions)
        .children(errors)
    }

    fn art_buttons(
        &self,
        entry: &Instance,
        kind: InstanceArt,
        cx: &Context<'_, Self>,
    ) -> (Div, Option<Div>) {
        let (label, reset) = match kind {
            InstanceArt::Icon => ("instance-settings.icon", "instance-settings.reset-icon"),
            InstanceArt::Cover => ("instance-settings.cover", "instance-settings.reset-cover"),
        };
        let art = self.library.art.state(entry, kind);
        let busy = self.settings_readonly()
            || art.is_some_and(|art| art.busy())
            || self.instance_folder_is_busy(entry.location().directory());
        let target = entry.clone();
        let change = button(label, Tone::Normal, cx)
            .label(tr(cx, label))
            .disabled(busy)
            .debug_selector(move || label.into())
            .on_click(cx.listener(move |view, _, _, cx| {
                view.change_art(target.clone(), kind, Some(label), cx)
            }));
        let mut group = h_flex().flex_wrap().gap_1().child(change);
        let target = entry.clone();
        let restore =
            cx.listener(move |view, _, _, cx| view.change_art(target.clone(), kind, None, cx));
        if art.is_some_and(|art| art.can_reset()) {
            group = group.child(
                library::icon_button(reset, DesignIcon::RotateCcw, tr(cx, reset), cx)
                    .disabled(busy)
                    .on_click(restore),
            );
        }
        if kind == InstanceArt::Cover {
            group = group.child(Self::wallpaper_button(entry.clone(), cx).disabled(busy));
        }
        let error = art.and_then(|art| art.error()).map(|error| {
            div()
                .text_xs()
                .text_color(cx.theme().danger)
                .child(format!("{} · {error}", tr(cx, label)))
        });
        (group, error)
    }

    fn change_art(
        &mut self,
        entry: Instance,
        kind: InstanceArt,
        prompt: Option<&'static str>,
        cx: &mut Context<'_, Self>,
    ) {
        let Some(data) = self.paths.clone() else {
            return;
        };
        let Some(key) = self.library.art.begin_edit(&entry, kind) else {
            return;
        };
        let selection = prompt.map(|label| choose_file(tr(cx, label), cx));
        let events = self.events.clone();
        cx.notify();
        let edit = async move {
            let source = match selection {
                Some(picker) => picker.await.map(|path| path.map(Some)),
                None => Ok(Some(None)),
            };
            match source {
                Ok(Some(path)) => Some(
                    save_artwork(kind, &events, data, entry, path)
                        .await
                        .map_err(|error| error.to_string()),
                ),
                Ok(None) => None,
                Err(error) => Some(Err(error)),
            }
        };
        Self::art_task(key, edit, cx).detach();
    }

    fn manage_actions(&self, entry: &Instance, dirty: bool, cx: &Context<'_, Self>) -> Div {
        let [open, remove] = self.instance_folder_buttons(entry, cx);
        let open = open.secondary().icon(DesignIcon::FolderOpen);
        let remove = self
            .guard_action(remove, dirty, cx)
            .debug_selector(|| "instance-settings-delete".into())
            .ghost()
            .icon(DesignIcon::Trash)
            .text_color(cx.theme().danger);
        let upgrade = self.instance_upgrade_button(entry, cx).map(|b| {
            self.guard_action(b, dirty, cx)
                .secondary()
                .icon(DesignIcon::CircleArrowUp)
        });
        let export = self.instance_export_button(entry, cx).map(|b| {
            self.guard_action(b, dirty, cx)
                .secondary()
                .icon(DesignIcon::Package)
        });
        h_flex()
            .flex_wrap()
            .gap_2()
            .child(open)
            .children(upgrade)
            .children(export)
            .child(div().flex_1())
            .child(remove)
    }

    fn guard_action(&self, button: Button, dirty: bool, cx: &App) -> Button {
        if self.settings_readonly() {
            return button
                .disabled(true)
                .tooltip(tr(cx, "instances.memory.readonly"));
        }
        button.when(dirty, |b| {
            b.disabled(true).tooltip(tr(cx, "instances.memory.finish"))
        })
    }
}

fn loader_row(kind: &str, build: Option<&str>) -> Div {
    let label = super::super::loader_label(kind);
    let value = build.map_or_else(|| label.clone(), str::to_owned);
    h_flex()
        .w_full()
        .min_w_0()
        .gap_3()
        .justify_between()
        .child(div().text_sm().min_w_0().flex_1().child(label))
        .child(div().text_sm().flex_shrink_0().child(value))
}

fn dialog_body(
    content: Option<Div>,
    focus: Option<&FocusHandle>,
    prompted: &Rc<Cell<bool>>,
    editor: Option<&Entity<MemoryEditor>>,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    if let Some(content) = content {
        prompted.set(false);
        return content;
    }
    let body = v_flex()
        .gap_3()
        .child(
            axlauncher_ui::Label::new(tr(cx, "instances.memory.instance-changed"))
                .id("instance-changed"),
        )
        .children(editor.cloned());
    let Some(focus) = focus.cloned() else {
        return body;
    };
    if prompted.get() || editor.is_some_and(|editor| editor.read(cx).saving()) {
        return body;
    }
    let prompted = prompted.clone();
    let editor = editor.cloned();
    window.defer(cx, move |window, cx| {
        if focus.contains_focused(window, cx)
            && !prompted.replace(true)
            && allow_close(editor.as_ref(), window, cx)
        {
            window.close_dialog(cx);
        }
    });
    body
}

fn allow_close(editor: Option<&Entity<MemoryEditor>>, window: &mut Window, cx: &mut App) -> bool {
    editor.is_none_or(|editor| MemoryEditor::allow_close(editor, window, cx))
}

fn settings_title(editor: Option<Entity<MemoryEditor>>, cx: &App) -> Div {
    let close = library::icon_button(
        "instance-settings-close",
        DesignIcon::X,
        tr(cx, "instance-settings.close"),
        cx,
    )
    .on_click(move |_, window, cx| {
        if allow_close(editor.as_ref(), window, cx) {
            window.close_dialog(cx);
        }
    });
    h_flex()
        .w_full()
        .gap_3()
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(tr(cx, "instance-settings.title")),
        )
        .child(close)
}

fn pack_meta(entry: &Instance, cx: &App) -> Option<Div> {
    use axlauncher_core::desktop::content_catalog::Provider;
    let link = entry.pack_link()?;
    let provider = crate::project_content::provider_label(Provider::from(link.project.platform()?));
    let label = crate::i18n::interpolate(
        tr(cx, "modpack-link.meta"),
        &[("version", &link.version_label)],
    );
    Some(axlauncher_ui::list_meta(
        Some(DesignIcon::Package.into()),
        format!("{provider} · {label}"),
        cx,
    ))
}
