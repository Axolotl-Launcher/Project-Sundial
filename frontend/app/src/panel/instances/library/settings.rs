// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Per-instance settings use the same dialog stack as the editors they launch.
use super::RootView;
use crate::{i18n::tr, panel::java::InstancePicker};
use axlauncher_core::desktop::{
    instance_model::{Instance, InstanceId},
    instance_queries::{InstanceArt, save_artwork},
};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, App, ButtonVariants, Context, DesignIcon, Disableable, Div, FocusHandle,
    FontWeight, ScrollableElement, Window, WindowExt, choose_file, div, h_flex,
    library::{self, Tone, button},
    open_quiet_dialog, px, v_flex,
};
use std::{cell::OnceCell, path::Path, rc::Rc};

fn removed_instance_body(focus: Option<&FocusHandle>, window: &mut Window, cx: &mut App) -> Div {
    let Some(focus) = focus.cloned() else {
        return div();
    };
    // A nested editor or a newer dialog may now own the top of the stack.
    window.defer(cx, move |window, cx| {
        if focus.contains_focused(window, cx) {
            window.close_dialog(cx);
        }
    });
    div()
}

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
        let root = cx.weak_entity();
        let id = entry.id();
        let path = path.to_owned();
        let owner = Rc::new(OnceCell::<FocusHandle>::new());
        let scope = owner.clone();
        open_quiet_dialog(window, cx, move |dialog, window, cx| {
            let width = px(620.).min(window.viewport_size().width - px(48.));
            let height = (window.viewport_size().height - px(160.)).max(px(140.));
            let content = root
                .update(cx, |view, cx| view.settings_body(&path, id, cx))
                .ok()
                .flatten()
                .unwrap_or_else(|| removed_instance_body(scope.get(), window, cx));
            dialog
                .width(width)
                .close_button(false)
                .title(settings_title(cx))
                .child(
                    div()
                        .id("instance-settings")
                        .debug_selector(|| "instance-settings".into())
                        .max_h(height)
                        .overflow_y_scrollbar()
                        .py_1()
                        .child(content),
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
        cx: &mut Context<'_, Self>,
    ) -> Option<Div> {
        let entry = self.instances.find(path).filter(|entry| entry.id() == id)?;
        let (cover, badge) = self.library.art.instance_art(entry, false, cx);
        let identity = v_flex()
            .min_w_0()
            .flex_1()
            .gap_1()
            .child(
                div()
                    .truncate()
                    .text_lg()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(entry.name().to_owned()),
            )
            .child(Self::version_line(entry, cx).children(pack_meta(entry, cx)));
        let head = h_flex().gap_3().child(badge).child(identity).children(
            self.rename_instance_button(entry, cx)
                .map(|b| b.ghost().icon(DesignIcon::Pencil)),
        );
        let runtime =
            library::settings_group(tr(cx, "instance-settings.runtime"), DesignIcon::Cpu, cx)
                .child(InstancePicker::new(self.java.clone(), entry))
                .children(self.instance_memory_button(entry, cx).map(|b| {
                    library::settings_row(
                        tr(cx, "settings.memory.title"),
                        b.secondary().icon(DesignIcon::MemoryStick),
                    )
                }))
                .children(
                    self.instance_isolation_button(entry, cx).map(|b| {
                        library::settings_row(tr(cx, "settings.paths.game"), b.secondary())
                    }),
                );
        let files =
            library::settings_group(tr(cx, "instance-settings.manage"), DesignIcon::Folder, cx)
                .child(self.manage_actions(entry, cx))
                .children(self.render_instance_export(entry, cx));
        Some(
            v_flex()
                .gap_3()
                .w_full()
                .child(head)
                .child(runtime)
                .child(files)
                .child(self.appearance_controls(entry, cover, cx)),
        )
    }

    fn appearance_controls(&self, entry: &Instance, cover: Div, cx: &Context<'_, Self>) -> Div {
        let mut actions = h_flex().flex_wrap().gap_2();
        let mut errors = Vec::new();
        for kind in [InstanceArt::Icon, InstanceArt::Cover] {
            let (group, error) = self.art_buttons(entry, kind, cx);
            errors.extend(error);
            actions = actions.child(group);
        }
        library::settings_group(
            tr(cx, "instance-settings.appearance"),
            DesignIcon::Image,
            cx,
        )
        .child(cover.h(px(90.)))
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
        let busy = self.paths.is_none()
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
        cx.spawn(async move |view, cx| {
            let result = edit.await;
            view.update(cx, |view, cx| view.finish_art(key, result, cx))
                .unwrap_or_else(|error| tracing::debug!(%error, "Instance settings closed"));
        })
        .detach();
    }

    fn manage_actions(&self, entry: &Instance, cx: &Context<'_, Self>) -> Div {
        let [open, remove] = self.instance_folder_buttons(entry, cx);
        let open = open.secondary().icon(DesignIcon::FolderOpen);
        let remove = remove
            .debug_selector(|| "instance-settings-delete".into())
            .ghost()
            .icon(DesignIcon::Trash)
            .text_color(cx.theme().danger);
        let upgrade = self
            .instance_upgrade_button(entry, cx)
            .map(|b| b.secondary().icon(DesignIcon::CircleArrowUp));
        let export = self
            .instance_export_button(entry, cx)
            .map(|b| b.secondary().icon(DesignIcon::Package));
        h_flex()
            .flex_wrap()
            .gap_2()
            .child(open)
            .children(upgrade)
            .children(export)
            .child(div().flex_1())
            .child(remove)
    }
}

fn settings_title(cx: &App) -> Div {
    let close = library::icon_button(
        "instance-settings-close",
        DesignIcon::X,
        tr(cx, "instance-settings.close"),
        cx,
    )
    .on_click(|_, window, cx| window.close_dialog(cx));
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
