// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::path::{Path, PathBuf};

use axlauncher_core::desktop::instance_model::Instance;
use axlauncher_core::desktop::java::JavaCatalog;
use axlauncher_ui as gpui;
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    Anchor, AnyElement, App, Button, ButtonVariants, Context, Disableable, ElementId, Entity,
    IconName, IntoElement, QuietMenu, QuietMenuItem, RenderOnce, WeakEntity, Window, h_flex,
    quiet_dropdown, skeleton_block, skeleton_group, v_flex,
};

use super::operation::preference_owner;
use super::{JavaPanel, Operation, java_feedback, java_id, runtime_title};
use crate::i18n::tr;

#[derive(IntoElement)]
pub(in crate::panel) struct InstancePicker {
    panel: Entity<JavaPanel>,
    instance: Instance,
    readonly: bool,
}

impl InstancePicker {
    pub(in crate::panel) fn new(
        panel: Entity<JavaPanel>,
        entry: &Instance,
        readonly: bool,
    ) -> Self {
        Self {
            panel,
            instance: entry.clone(),
            readonly,
        }
    }

    fn render_control(&self, panel: &JavaPanel, label: String, cx: &App) -> AnyElement {
        let Some(catalog) = panel.snapshot() else {
            return self.placeholder(panel, cx);
        };
        let selected = catalog.instance_preference(&self.instance);
        let title = selection_title(&catalog, selected, cx);
        let target = InstanceChoice {
            panel: self.panel.downgrade(),
            scope: panel.scope,
            instance: self.instance.clone(),
        };
        let id = java_id("instance-java-menu", self.instance.location().directory());
        let trigger = Button::new(id)
            .label(title)
            .accessibility_label(label)
            .icon(IconName::ChevronDown)
            .secondary()
            .h(gpui::px(34.))
            .rounded(gpui::px(9.))
            .max_w_full()
            .when_some(selected, |trigger, path| {
                trigger.tooltip(path.display().to_string())
            });
        quiet_dropdown(
            trigger,
            Anchor::TopLeft,
            self.readonly || panel.busy(),
            move |menu, _, cx| target.menu(menu, &catalog, cx),
        )
    }
}

impl RenderOnce for InstancePicker {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let panel = self.panel.read(cx);
        let label = tr(cx, "settings.java.title").to_owned();
        let hint = match panel.snapshot() {
            Some(catalog) if catalog.instance_preference(&self.instance).is_some() => {
                tr(cx, "instance-settings.java-pinned")
            }
            Some(_) => tr(cx, "instance-settings.java-auto"),
            None if panel.root().is_none() => tr(cx, "settings.data-directory.required"),
            None if panel.busy() => "",
            None => tr(cx, "instance-settings.java-unavailable"),
        };
        v_flex()
            .id(java_id(
                "instance-java-picker",
                self.instance.location().directory(),
            ))
            .gap_1()
            .child(gpui::library::settings_row_with_hint(
                tr(cx, "settings.java.title"),
                hint,
                h_flex()
                    .w_56()
                    .min_w_0()
                    .justify_end()
                    .child(self.render_control(panel, label, cx)),
                cx,
            ))
            .children(java_feedback(
                panel,
                Some(&preference_owner(&self.instance)),
                cx,
            ))
    }
}

impl InstancePicker {
    fn placeholder(&self, panel: &JavaPanel, cx: &App) -> AnyElement {
        if panel.busy() {
            return skeleton_group(
                "instance-java-loading",
                tr(cx, "instance-settings.java-loading"),
            )
            .w_full()
            .child(skeleton_block(cx).h(gpui::px(34.)).rounded(gpui::px(9.)))
            .into_any_element();
        }
        let target = self.panel.clone();
        Button::new("instance-java-retry")
            .disabled(panel.root().is_none())
            .secondary()
            .label(tr(cx, "instance-settings.java-retry"))
            .on_click(move |_, _, cx| {
                target.update(cx, JavaPanel::refresh);
            })
            .into_any_element()
    }
}

fn selection_title(catalog: &JavaCatalog, selected: Option<&Path>, cx: &App) -> String {
    let Some(selected) = selected else {
        return tr(cx, "instances.create.loader.automatic").into();
    };
    catalog
        .available()
        .iter()
        .find(|runtime| runtime.path() == selected)
        .map_or_else(
            || tr(cx, "instance-settings.java-fallback").into(),
            runtime_title,
        )
}

#[derive(Clone)]
struct InstanceChoice {
    panel: WeakEntity<JavaPanel>,
    scope: u64,
    instance: Instance,
}

impl InstanceChoice {
    fn menu(&self, menu: QuietMenu, catalog: &JavaCatalog, cx: &App) -> QuietMenu {
        let selected = catalog.instance_preference(&self.instance);
        let mut menu = menu.scrollable(true).item(self.item(
            tr(cx, "instances.create.loader.automatic").into(),
            None,
            selected,
        ));
        for runtime in catalog.available() {
            let title = format!("{} · {}", runtime_title(runtime), runtime.path().display());
            menu = menu.item(self.item(title, Some(runtime.path().to_owned()), selected));
        }
        menu
    }

    fn item(&self, label: String, path: Option<PathBuf>, selected: Option<&Path>) -> QuietMenuItem {
        let checked = path.as_deref() == selected;
        let id = path.as_deref().map_or_else(
            || ElementId::Name("instance-java-automatic".into()),
            |path| java_id("instance-java-option", path),
        );
        let item = QuietMenuItem::new(label).id(id).checked(checked);
        if checked {
            return item;
        }
        let target = self.clone();
        item.on_click(move |_, cx| {
            axlauncher_expected_discard::discard_expected(
                target
                    .panel
                    .update(cx, |view, cx| target.select(view, path.clone(), cx)),
                axlauncher_expected_discard::DiscardReason::EntityGone,
            );
        })
    }

    fn select(&self, view: &mut JavaPanel, path: Option<PathBuf>, cx: &mut Context<'_, JavaPanel>) {
        if self.scope != view.scope {
            return;
        }
        let operation = match self.instance.profile_id() {
            Some(profile) => Operation::Select {
                profile: profile.to_owned(),
                path,
            },
            None => Operation::SelectMinecraft {
                instance: Box::new(self.instance.clone()),
                path,
            },
        };
        view.run(operation, cx);
    }
}
