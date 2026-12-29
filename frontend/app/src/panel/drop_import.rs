// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! External drops share the live instance selection and the existing install dialogs.

use axlauncher_core::desktop::{
    bootstrap::DataRoot,
    content::{
        ContentDestination, ContentInstance, DesktopContent, LocalArchive, LocalInstall,
        ResourceKind,
    },
    modpacks::{DroppedFile, ModpackInspectView},
    system_access::dropped_server,
};
use axlauncher_scheduler::FrontendScheduler;
use axlauncher_ui::prelude::*;
use axlauncher_ui::{Context, ExternalPaths, Placement, Window, WindowExt, px, rems};

use crate::{
    i18n::{interpolate, tr},
    project_content::operation_error_key,
    ui_scheduler::{submit_latest_window_reply, submit_window_reply},
};

use super::RootView;
mod feedback;
mod fields;
mod tray;

/// Maximum number of local files inspected in a single drop.
const MAX_DROP_FILES: usize = 128;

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
                Ok(DroppedFile::Resource(archive)) => batch.resources.push(Row {
                    name,
                    kind: archive.unambiguous_kind(),
                    archive,
                }),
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
        if window.has_active_dialog(cx) || window.has_active_sheet(cx) {
            return;
        }
        if paths.is_empty() {
            self.receive_text(window, cx);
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
                view.review_drop(data, result, selected, window, cx);
            },
            window,
            cx,
        );
    }

    fn review_drop(
        &mut self,
        data: DataRoot,
        result: Result<Batch, &'static str>,
        selected: Option<super::InstanceId>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if !self
            .paths
            .as_ref()
            .is_some_and(|root| root.same_content_scope(&data))
        {
            self.show_operation_error(tr(cx, "content-index.instance-changed"));
            return;
        }
        if window.has_active_dialog(cx) || window.has_active_sheet(cx) {
            return;
        }
        let batch = match result {
            Ok(batch) => batch,
            Err(server) => return self.offer_login(Some(server), window, cx),
        };
        if batch.resources.is_empty() {
            self.show_skipped(batch.skipped, cx);
            self.review_packs(&data, batch.packs, window, cx);
            return;
        }
        self.review_batch(data, batch, selected, window, cx);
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
            let mut form = Review::new(data, batch, targets, service, cx);
            form.load_worlds(window, cx);
            form
        });
        let narrow = window.viewport_size().width < px(920.);
        let placement = if narrow {
            Placement::Bottom
        } else {
            Placement::Right
        };
        window.open_sheet_at(placement, cx, move |sheet, window, cx| {
            let sheet = if narrow {
                sheet.size(window.viewport_size().height * 0.8)
            } else {
                sheet.size(rems(26.))
            };
            let confirm = Self::confirmation(root.clone());
            let (body, footer) =
                form.update(cx, |form, cx| (form.body(cx), form.footer(cx, confirm)));
            sheet
                .resizable(false)
                .title(tr(cx, "drop.title"))
                .child(body)
                .footer(footer)
        });
    }

    fn confirmation(
        root: axlauncher_ui::WeakEntity<Self>,
    ) -> impl Fn(Selection<'_>, &mut Window, &mut axlauncher_ui::App) {
        move |selection, window, cx| {
            root.update(cx, |view, cx| view.import_resources(selection, window, cx))
                .unwrap_or_else(|error| tracing::debug!(%error, "Drop target closed"));
        }
    }

    fn receive_text(&self, window: &Window, cx: &mut Context<'_, Self>) {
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
    }

    fn offer_login(
        &mut self,
        server: Option<&'static str>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if window.has_active_dialog(cx) || window.has_active_sheet(cx) {
            return;
        }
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
        selection: Selection<'_>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let Selection {
            data,
            target,
            service,
            items,
            packs,
        } = selection;
        if !self
            .paths
            .as_ref()
            .is_some_and(|current| current.same_content_scope(data))
        {
            self.show_operation_error(tr(cx, "content-index.instance-changed"));
            return;
        }
        self.review_packs(data, packs, window, cx);
        let Some(target) = target.filter(|_| !items.is_empty()) else {
            return;
        };
        if self
            .instances
            .find(target.instance.directory())
            .and_then(|entry| entry.content_instance())
            .as_ref()
            != Some(&target.instance)
        {
            self.show_operation_error(tr(cx, "content-index.instance-changed"));
            return;
        }

        let operation = service.install_local(&target.instance, items);
        let label = target.label.clone();
        submit_window_reply(
            &self.ui,
            "drop-install",
            async move { operation?.result().await },
            move |view, result, _, cx| match result {
                Ok(output) => view.finish_drop(output.report, &label, cx),
                Err(error) => view.show_operation_error(tr(cx, operation_error_key(error))),
            },
            window,
            cx,
        );
    }
}

struct Target {
    instance: ContentInstance,
    label: String,
    detail: String,
    selected: bool,
}

/// Only a confirmed selection crosses the dialog boundary.
struct Selection<'a> {
    data: &'a DataRoot,
    target: Option<&'a Target>,
    service: &'a DesktopContent,
    items: Vec<LocalInstall>,
    packs: Vec<ModpackInspectView>,
}

struct Review {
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
                let error = result.is_err();
                form.worlds = result.unwrap_or_default();
                form.world = (form.worlds.len() == 1).then_some(0);
                form.status = match (error, form.worlds.is_empty()) {
                    (true, _) => Some("content-cart.worlds-failed"),
                    (_, true) => Some("content-cart.no-worlds"),
                    _ => None,
                };
                cx.refresh_windows();
            },
            window,
            cx,
        );
    }
}
