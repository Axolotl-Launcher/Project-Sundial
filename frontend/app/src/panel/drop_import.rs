// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! External drops share the live instance selection and the existing install dialogs.

use axlauncher_core::desktop::{
    accounts::dropped_server,
    bootstrap::DataRoot,
    content::{
        ContentDestination, ContentInstance, DesktopContent, LocalArchive, LocalInstall,
        ResourceKind,
    },
    modpacks::{DroppedFile, ModpackInspectView},
};
use axlauncher_scheduler::FrontendScheduler;
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    Context, DialogFooter, Div, ExternalPaths, NoteTone, WeakEntity, Window, WindowExt, cart_field,
    cart_note, open_quiet_dialog, primary_button, rems, secondary_button, v_flex,
};

use crate::{
    i18n::{interpolate, tr},
    project_content::{kind_label, operation_error_key},
    ui_scheduler::{submit_latest_window_reply, submit_window_reply, ui_scheduler},
};

use super::RootView;
mod feedback;
mod fields;

/// Maximum number of local files inspected in a single drop.
const MAX_DROP_FILES: usize = 128;
const LIST_HEIGHT: axlauncher_ui::Rems = rems(15.);

#[derive(Default)]
struct Batch {
    resources: Vec<Row>,
    packs: Vec<ModpackInspectView>,
    skipped: Vec<String>,
}

impl Batch {
    async fn inspect(
        paths: Vec<std::path::PathBuf>,
        inspector: axlauncher_core::desktop::modpacks::ModpackClient,
    ) -> Result<Self, &'static str> {
        let mut batch = Batch::default();
        let single = paths.len() == 1;
        for path in paths {
            let name = path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            match inspector.inspect_drop(path).await {
                Ok(DroppedFile::Pack(pack)) => batch.packs.push(pack),
                Ok(DroppedFile::Resource(archive)) => {
                    let kind = match archive.kinds() {
                        [kind] => Some(*kind),
                        _ => None,
                    };
                    batch.resources.push(Row {
                        name,
                        archive,
                        kind,
                    });
                }
                Ok(DroppedFile::Shortcut(server)) if single => return Err(server),
                _ => batch.skipped.push(name),
            }
        }
        Ok(batch)
    }
}

struct Row {
    name: String,
    archive: LocalArchive,
    kind: Option<ResourceKind>,
}

impl Row {
    fn install(&self, world: Option<&String>) -> Option<LocalInstall> {
        let destination = match self.kind? {
            ResourceKind::Mod => ContentDestination::Mods,
            ResourceKind::ResourcePack => ContentDestination::ResourcePacks,
            ResourceKind::ShaderPack => ContentDestination::ShaderPacks,
            ResourceKind::DataPack => ContentDestination::DataPacks(world?.clone()),
            _ => return None,
        };
        self.archive.select(destination)
    }
}

impl RootView {
    pub(super) fn receive_drop(
        &mut self,
        paths: &ExternalPaths,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let paths = paths.paths();
        if window.has_active_dialog(cx) {
            return;
        }
        if paths.is_empty() {
            let id = axlauncher_ui::drop_window(window);
            let text = cx
                .background_executor()
                .spawn(async move { dropped_server(id) });
            submit_window_reply(
                &self.ui,
                "drop-text",
                text,
                |view, text, window, cx| {
                    view.offer_login(text, window, cx);
                },
                window,
                cx,
            );
            return;
        }
        if paths.len() > MAX_DROP_FILES {
            self.show_operation_error(interpolate(
                tr(cx, "drop.limit"),
                &[("count", &MAX_DROP_FILES.to_string())],
            ));
            cx.notify();
            return;
        }
        let Some(data) = self.paths.clone() else {
            self.show_operation_error(tr(cx, "content-index.instance-changed"));
            cx.notify();
            return;
        };
        let selected = self
            .content_instance()
            .or_else(|| self.selected_instance_id());
        let inspector = self.modpacks.clone();
        let paths = paths.to_vec();
        let inspect = Batch::inspect(paths, inspector);
        submit_window_reply(
            &self.ui,
            "inspect-drop",
            inspect,
            move |view, result, window, cx| {
                if !view
                    .paths
                    .as_ref()
                    .is_some_and(|root| root.same_content_scope(&data))
                {
                    view.show_operation_error(tr(cx, "content-index.instance-changed"));
                    return;
                }
                let batch = match result {
                    Ok(batch) => batch,
                    Err(server) => return view.offer_login(Some(server), window, cx),
                };
                if batch.resources.is_empty() {
                    view.show_skipped(batch.skipped, cx);
                    view.review_packs(&data, batch.packs, window, cx);
                    return;
                }
                view.review_batch(data, batch, selected, window, cx);
            },
            window,
            cx,
        );
    }

    fn review_batch(
        &mut self,
        data: DataRoot,
        batch: Batch,
        selected: Option<super::InstanceId>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let targets = self
            .instances
            .entries()
            .filter_map(|entry| {
                let instance = entry.content_instance()?;
                let label = entry.name().to_owned();
                let detail = entry.location().working_directory().display().to_string();
                Some(Target {
                    instance,
                    label,
                    detail,
                    selected: selected == Some(entry.id()),
                })
            })
            .collect::<Vec<_>>();
        if targets.is_empty() {
            self.show_operation_error(tr(cx, "content-index.no-instance"));
            self.review_packs(&data, batch.packs, window, cx);
            return;
        }
        let service = self.content_client.bind(data.clone());
        let root = cx.entity().downgrade();
        let form = cx.new(|cx| {
            let target = targets
                .iter()
                .position(|choice| choice.selected)
                .or_else(|| (targets.len() == 1).then_some(0));
            let mut form = Review {
                root,
                data,
                batch,
                targets,
                target,
                worlds: Vec::new(),
                world: None,
                status: None,
                service,
                ui: ui_scheduler(cx),
            };
            form.load_worlds(window, cx);
            form
        });
        open_quiet_dialog(window, cx, move |dialog, _, cx| {
            let (body, footer) = form.update(cx, |form, cx| (form.body(cx), form.footer(cx)));
            dialog
                .title(tr(cx, "drop.title"))
                .child(body)
                .footer(footer)
        });
    }

    fn offer_login(
        &mut self,
        server: Option<&'static str>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let Some(server) = server else {
            self.show_operation_error(tr(cx, "drop.invalid-link"));
            return;
        };
        if !self
            .accounts
            .update(cx, |panel, cx| panel.offer_server(server, window, cx))
        {
            self.show_operation_error(tr(cx, "drop.account-busy"));
        }
    }

    fn review_packs(
        &self,
        data: &DataRoot,
        packs: Vec<ModpackInspectView>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        for pack in packs.into_iter().rev() {
            self.show_local_pack(data, Ok(Some(pack)), window, cx);
        }
    }

    fn import_resources(
        &mut self,
        review: &Review,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let Some(target) = review.selected() else {
            return;
        };
        if !self
            .paths
            .as_ref()
            .is_some_and(|data| data.same_content_scope(&review.data))
            || self
                .instances
                .find(target.instance.directory())
                .and_then(|entry| entry.content_instance())
                .as_ref()
                != Some(&target.instance)
        {
            self.show_operation_error(tr(cx, "content-index.instance-changed"));
            return;
        }
        let items = review.items();
        if !items.is_empty() {
            let operation = review.service.install_local(&target.instance, items);
            let label = target.label.clone();
            submit_window_reply(
                &self.ui,
                "drop-install",
                async move { operation?.result().await },
                move |view, result, _, cx| {
                    let output = match result {
                        Ok(output) => output,
                        Err(error) => {
                            return view.show_operation_error(tr(cx, operation_error_key(error)));
                        }
                    };
                    view.finish_drop(output.report, &label, cx);
                },
                window,
                cx,
            );
        }
        self.review_packs(&review.data, review.batch.packs.clone(), window, cx);
    }
}

struct Target {
    instance: ContentInstance,
    label: String,
    detail: String,
    selected: bool,
}

struct Review {
    root: WeakEntity<RootView>,
    data: DataRoot,
    service: DesktopContent,
    ui: FrontendScheduler,
    batch: Batch,
    targets: Vec<Target>,
    target: Option<usize>,
    worlds: Vec<String>,
    world: Option<usize>,
    status: Option<&'static str>,
}

impl Review {
    fn selected(&self) -> Option<&Target> {
        self.targets.get(self.target?)
    }

    fn items(&self) -> Vec<LocalInstall> {
        let world = self.world.and_then(|index| self.worlds.get(index));
        self.batch
            .resources
            .iter()
            .filter_map(|row| row.install(world))
            .collect()
    }

    fn needs_world(&self) -> bool {
        self.batch
            .resources
            .iter()
            .any(|row| row.kind == Some(ResourceKind::DataPack))
    }

    fn load_worlds(&mut self, window: &Window, cx: &mut Context<'_, Self>) {
        self.worlds.clear();
        self.world = None;
        self.status = None;
        let Some(target) = self.selected().filter(|_| self.needs_world()) else {
            return;
        };
        let instance = target.instance.clone();
        let service = self.service.clone();
        self.status = Some("drop.loading");
        submit_latest_window_reply(
            &self.ui,
            "drop-worlds",
            async move { service.data_pack_worlds(&instance).await },
            |form, result, _, cx| {
                form.status = match result {
                    Ok(worlds) if worlds.is_empty() => Some("content-cart.no-worlds"),
                    Ok(worlds) => {
                        form.world = (worlds.len() == 1).then_some(0);
                        form.worlds = worlds;
                        None
                    }
                    Err(_) => Some("content-cart.worlds-failed"),
                };
                cx.refresh_windows();
            },
            window,
            cx,
        );
    }

    fn body(&self, cx: &Context<'_, Self>) -> Div {
        let label = self.selected().map_or_else(
            || tr(cx, "home.choose-instance").to_owned(),
            |target| target.label.clone(),
        );
        let picker = fields::picker(
            "drop-target",
            label,
            self.target,
            self.targets
                .iter()
                .map(|target| format!("{} · {}", target.label, target.detail))
                .collect(),
            |form, index, window, cx| {
                form.target = Some(index);
                form.load_worlds(window, cx);
            },
            cx,
        );
        let mut body = v_flex()
            .gap_3()
            .child(cart_field(tr(cx, "drop.target"), picker, cx));
        if self.needs_world() && self.target.is_some() {
            if let Some(key) = self.status {
                body = body.child(cart_note(tr(cx, key), NoteTone::Muted, None, cx));
            } else {
                let label = self
                    .world
                    .and_then(|index| self.worlds.get(index))
                    .cloned()
                    .unwrap_or_else(|| tr(cx, "drop.choose-world").to_owned());
                let picker = fields::picker(
                    "drop-world",
                    label,
                    self.world,
                    self.worlds.clone(),
                    |form, index, _, _| form.world = Some(index),
                    cx,
                );
                body = body.child(cart_field(tr(cx, "content-cart.world"), picker, cx));
            }
        }
        body.child(self.rows(cx))
            .child(cart_note(tr(cx, "drop.note"), NoteTone::Muted, None, cx))
    }

    fn rows(&self, cx: &Context<'_, Self>) -> impl IntoElement + use<> {
        let mut rows = v_flex()
            .id("drop-files")
            .gap_2()
            .max_h(LIST_HEIGHT)
            .overflow_y_scroll();
        for (index, row) in self.batch.resources.iter().enumerate() {
            if row.archive.kinds().len() == 1 {
                let kind = row.archive.kinds()[0];
                rows = rows.child(fields::file_row(&row.name, kind_label(kind, cx), cx));
            } else {
                let selected = row
                    .archive
                    .kinds()
                    .iter()
                    .position(|kind| Some(*kind) == row.kind);
                let label = row
                    .kind
                    .map_or_else(|| tr(cx, "drop.choose-kind"), |kind| kind_label(kind, cx));
                let choices = row
                    .archive
                    .kinds()
                    .iter()
                    .map(|kind| kind_label(*kind, cx).to_owned())
                    .collect();
                let picker = fields::picker(
                    ("drop-kind", index),
                    label.to_owned(),
                    selected,
                    choices,
                    move |form, choice, window, cx| {
                        let row = &mut form.batch.resources[index];
                        row.kind = row.archive.kinds().get(choice).copied();
                        form.load_worlds(window, cx);
                    },
                    cx,
                );
                rows = rows.child(cart_field(row.name.clone(), picker, cx));
            }
        }
        for pack in &self.batch.packs {
            rows = rows.child(fields::file_row(
                pack.name(),
                tr(cx, "drop.review-pack"),
                cx,
            ));
        }
        for name in &self.batch.skipped {
            rows = rows.child(fields::file_row(name, tr(cx, "drop.skipped"), cx));
        }
        rows
    }

    fn footer(&self, cx: &Context<'_, Self>) -> DialogFooter {
        let cancel = secondary_button("drop-cancel", false, cx)
            .label(tr(cx, "modpacks.cancel"))
            .on_click(|_, window, cx| window.close_dialog(cx));
        let disabled = self.target.is_none() || self.items().len() != self.batch.resources.len();
        let submit = primary_button("drop-import", disabled, cx)
            .label(tr(cx, "library.import"))
            .on_click(cx.listener(|form, _, window, cx| {
                window.close_dialog(cx);
                if let Some(view) = form.root.upgrade() {
                    view.update(cx, |view, cx| view.import_resources(form, window, cx));
                }
            }));
        DialogFooter::new().child(cancel).child(submit)
    }
}
