// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_core::desktop::launching::{self, LoaderBuild};
use axlauncher_ui::{AsyncWindowContext, Context, SearchableVec, SharedString, WeakEntity, Window};

use crate::i18n::language;

use super::choices::loader_build_choices;
use super::{AUTOMATIC, ProfileCreation, set_picker};

impl ProfileCreation {
    pub(super) fn load_loader_versions(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.refresh_adjuncts(window, cx);
        self.refresh_fabric_api(cx);
        let revision = self.loader_catalog.restart();
        self.loader_version.update(cx, |picker, cx| {
            picker.set_items(SearchableVec::new(vec![]), window, cx);
        });
        cx.notify();
        let (false, Some(kind), Some(game)) = (
            self.manual,
            self.loader_kind(cx),
            self.minecraft.read(cx).selected_value().cloned(),
        ) else {
            return;
        };
        let reply =
            launching::loader_versions(&self.events, self.options.clone(), kind, game.to_string());
        let request = cx.spawn_in(window, async move |view, cx| {
            Self::complete_loader_request(
                view,
                cx,
                revision,
                reply.await.map_err(|error| error.to_string()),
            );
        });
        self.loader_catalog.loading(request);
    }

    fn set_loader_versions(
        &mut self,
        revision: u64,
        result: Result<Vec<LoaderBuild>, String>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if !self.loader_catalog.accepts(revision) {
            return;
        }
        match result {
            Ok(versions) if versions.is_empty() => self.loader_catalog.empty(),
            Ok(versions) => {
                let automatic = SharedString::from(AUTOMATIC);
                let items = loader_build_choices(self.loader_kind(cx), &versions, language(cx));
                set_picker(&self.loader_version, items, &automatic, window, cx);
                self.loader_catalog.ready(versions);
            }
            Err(error) => self.loader_catalog.failed(error),
        }
        cx.notify();
    }

    fn complete_loader_request(
        view: WeakEntity<Self>,
        cx: &mut AsyncWindowContext,
        revision: u64,
        result: Result<Vec<LoaderBuild>, String>,
    ) {
        axlauncher_expected_discard::discard_expected(
            view.update_in(cx, |view, window, cx| {
                view.set_loader_versions(revision, result, window, cx)
            }),
            axlauncher_expected_discard::DiscardReason::EntityGone,
        );
    }
}
