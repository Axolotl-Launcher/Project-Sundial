// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Per-instance settings use the same dialog stack as the editors they launch.
use super::RootView;
use crate::{i18n::tr, panel::java::InstancePicker};
use axlauncher_core::desktop::instance_model::{Instance, InstanceId};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, App, ButtonVariants, Context, DesignIcon, Div, FontWeight, Icon,
    ScrollableElement, Window, div, h_flex, library, open_quiet_dialog, px, v_flex,
};
use std::path::Path;

impl RootView {
    pub(super) fn open_instance_settings(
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
        open_quiet_dialog(window, cx, move |dialog, window, cx| {
            let width = px(620.).min(window.viewport_size().width - px(48.));
            let height = (window.viewport_size().height - px(160.)).max(px(140.));
            let content = root
                .update(cx, |view, cx| view.settings_body(&path, id, cx))
                .ok()
                .flatten()
                .unwrap_or_else(|| div().child(tr(cx, "content-index.no-instance")));
            dialog
                .width(width)
                .title(tr(cx, "instance-settings.title"))
                .child(
                    div()
                        .id("instance-settings")
                        .debug_selector(|| "instance-settings".into())
                        .max_h(height)
                        .overflow_y_scrollbar()
                        .child(content),
                )
        });
    }

    fn settings_body(
        &self,
        path: &Path,
        id: InstanceId,
        cx: &mut Context<'_, Self>,
    ) -> Option<Div> {
        let entry = self.instances.find(path).filter(|entry| entry.id() == id)?;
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
        let head = h_flex()
            .gap_3()
            .child(
                h_flex()
                    .size(px(50.))
                    .justify_center()
                    .rounded_xl()
                    .bg(cx.theme().secondary)
                    .child(Icon::new(DesignIcon::Box).size(px(24.))),
            )
            .child(identity)
            .children(
                self.rename_instance_button(entry, cx)
                    .map(|b| b.ghost().icon(DesignIcon::Pencil)),
            );
        let runtime = section("instance-settings.runtime", DesignIcon::Cpu, cx)
            .when(self.accounts.read(cx).selected().is_none(), |v| {
                v.child(self.offline_player(cx))
            })
            .child(InstancePicker::new(self.java.clone(), entry))
            .child(
                h_flex()
                    .gap_2()
                    .flex_wrap()
                    .children(
                        self.instance_memory_button(entry, cx)
                            .map(|b| b.icon(DesignIcon::MemoryStick)),
                    )
                    .children(self.instance_isolation_button(entry, cx)),
            );
        let files = section("instance-settings.manage", DesignIcon::Folder, cx)
            .child(self.manage_actions(entry, cx))
            .children(self.render_instance_export(entry, cx));
        Some(
            v_flex()
                .gap_3()
                .w_full()
                .child(head)
                .child(runtime)
                .child(files),
        )
    }

    fn manage_actions(&self, entry: &Instance, cx: &Context<'_, Self>) -> Div {
        let [open, remove] = self.instance_folder_buttons(entry, cx);
        let open = open.icon(DesignIcon::FolderOpen);
        let remove = remove
            .ghost()
            .icon(DesignIcon::Trash)
            .text_color(cx.theme().danger);
        let upgrade = self
            .instance_upgrade_button(entry, cx)
            .map(|b| b.icon(DesignIcon::CircleArrowUp));
        let export = self
            .instance_export_button(entry, cx)
            .map(|b| b.icon(DesignIcon::Package));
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

fn section(key: &'static str, icon: DesignIcon, cx: &App) -> Div {
    v_flex()
        .gap_3()
        .rounded(px(14.))
        .p_4()
        .bg(library::surface(cx))
        .child(
            h_flex()
                .gap_2()
                .text_sm()
                .font_weight(FontWeight::SEMIBOLD)
                .child(
                    Icon::new(icon)
                        .size(px(16.))
                        .text_color(cx.theme().muted_foreground),
                )
                .child(tr(cx, key)),
        )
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
