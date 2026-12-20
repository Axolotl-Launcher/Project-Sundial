// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Head portraits for the accounts that are not currently selected.
use std::sync::Arc;

use axlauncher_core::desktop::{accounts::AccountId, player_skin::SkinRequest};
use axlauncher_ui::{App, AppContext, Context, RenderImage, Task};

use super::super::AccountsPanel;
use super::texture::Skin;

/// Portraits keyed by account, with the lookups still filling them in.
#[derive(Default)]
pub(in crate::panel::accounts) struct Portraits {
    heads: Vec<(AccountId, Arc<RenderImage>)>,
    lookups: Vec<Task<()>>,
}

impl Portraits {
    pub(in crate::panel::accounts) fn clear(&mut self, cx: &mut App) {
        self.lookups.clear();
        for (_, head) in self.heads.drain(..) {
            cx.drop_image(head, None);
        }
    }

    fn track(&mut self, lookup: Task<()>) {
        self.lookups.retain(|task| !task.is_ready());
        self.lookups.push(lookup);
    }

    fn get(&self, id: AccountId) -> Option<Arc<RenderImage>> {
        self.heads
            .iter()
            .find(|(owner, _)| *owner == id)
            .map(|(_, head)| head.clone())
    }

    fn put(&mut self, id: AccountId, head: Arc<RenderImage>, cx: &mut App) {
        match self.heads.iter_mut().find(|(owner, _)| *owner == id) {
            Some((_, current)) => cx.drop_image(std::mem::replace(current, head), None),
            None => self.heads.push((id, head)),
        }
    }
}

impl AccountsPanel {
    /// The head of `id`: the live one for the selected account, a looked-up one otherwise.
    pub(in crate::panel::accounts) fn portrait(&self, id: AccountId) -> Option<Arc<RenderImage>> {
        if self.selected().is_some_and(|account| account.id() == id) {
            return self.head();
        }
        self.portraits.get(id)
    }

    /// Fills in the portraits of the unselected accounts, online skins in the background.
    pub(in crate::panel::accounts) fn load_portraits(&mut self, cx: &mut Context<'_, Self>) {
        let Some(snapshot) = &self.snapshot else {
            return;
        };
        let selected = snapshot.selected().map(|account| account.id());
        let missing: Vec<_> = snapshot
            .iter()
            .filter(|account| Some(account.id()) != selected)
            .filter(|account| self.portraits.get(account.id()).is_none())
            .map(|account| (account.id(), SkinRequest::for_account(account)))
            .collect();
        for (id, request) in missing {
            self.look_up_portrait(id, request, cx);
        }
    }

    fn look_up_portrait(
        &mut self,
        id: AccountId,
        request: Option<SkinRequest>,
        cx: &mut Context<'_, Self>,
    ) {
        self.portraits.put(id, Skin::fallback(Some(id)).head(), cx);
        let Some(request) = request else {
            return;
        };
        let runtime = self.events.runtime();
        let job = cx.background_spawn(async move { Skin::online(request.load(&runtime)?, id) });
        let lookup = cx.spawn(async move |view, cx| {
            let skin = job.await.ok();
            view.update(cx, |panel, cx| panel.show_portrait(id, skin.as_ref(), cx))
                .unwrap_or_else(|error| tracing::debug!(%error, "Account view closed"));
        });
        self.portraits.track(lookup);
    }

    /// Replaces the default head once the account's own skin arrives.
    fn show_portrait(&mut self, id: AccountId, skin: Option<&Skin>, cx: &mut Context<'_, Self>) {
        if let Some(skin) = skin {
            self.portraits.put(id, skin.head(), cx);
            cx.notify();
        }
    }
}
