// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Selection is a draft. Only a settled account change updates the portrait.
use super::{AccountsPanel, Skin, texture};
use crate::i18n::tr;
use axlauncher_core::desktop::{
    accounts::{AccountId, AccountKey, Change},
    player_skin::{SavedSkin, SkinEdit},
};
use axlauncher_ui::{App, Context, RenderImage, Task, choose_file};
use std::sync::Arc;

#[derive(Default)]
pub(super) struct Library {
    entries: Vec<Entry>,
    pub selection: Option<Choice>,
    picking: Option<Task<()>>,
    pending: Option<Pending>,
    worn_png: Option<String>,
    worn_preset: Option<&'static str>,
}

struct Entry {
    saved: SavedSkin,
    thumbnail: Arc<RenderImage>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Choice {
    Preset(&'static str),
    Saved(usize),
}

pub(super) enum Pending {
    Cape,
    Applied(Skin),
    Imported(String),
    LibraryOnly,
}

impl Library {
    pub fn mark_worn(&mut self, skin: &Skin) {
        self.worn_preset = texture::presets(skin.slim)
            .iter()
            .position(|preset| preset.pixels == skin.pixels)
            .map(|index| texture::NAMES[index]);
        self.worn_png = match skin.encoded_png() {
            Ok(png) => Some(png),
            Err(error) => {
                tracing::debug!(%error,"Could not match current skin to library");
                None
            }
        };
    }

    pub fn worn(&self) -> Option<Choice> {
        self.entries
            .iter()
            .position(|entry| Some(&entry.saved.png) == self.worn_png.as_ref())
            .map(Choice::Saved)
            .or_else(|| self.worn_preset.map(Choice::Preset))
    }

    pub fn tiles(&self) -> impl ExactSizeIterator<Item = (Choice, &str, Arc<RenderImage>)> {
        self.entries.iter().enumerate().map(|(index, entry)| {
            (
                Choice::Saved(index),
                entry.saved.name.as_str(),
                entry.thumbnail.clone(),
            )
        })
    }

    fn choose(
        &mut self,
        choice: Option<Choice>,
        slim: Option<bool>,
        current: Option<bool>,
    ) -> Option<(String, Skin)> {
        let selected = match choice {
            Some(Choice::Preset(name)) => Some((
                name.to_owned(),
                Skin::preset(name, slim.or(current).unwrap_or(false)),
            )),
            Some(Choice::Saved(index)) => self.saved_preview(index, slim),
            None => None,
        };
        self.selection = selected.as_ref().and(choice);
        selected
    }

    pub fn choosing_file(&self) -> bool {
        self.picking.is_some()
    }

    fn begin_edit(&mut self, pending: Pending, started: bool) {
        self.pending = started.then_some(pending);
    }

    fn start_picker(&mut self, open: impl FnOnce() -> Task<()>) {
        self.picking.get_or_insert_with(open);
    }

    fn finish_picker(&mut self) -> bool {
        self.picking.take().is_some()
    }

    pub(super) fn finish(&mut self, success: bool) -> Option<Pending> {
        let pending = self.pending.take().filter(|_| success)?;
        if matches!(pending, Pending::Applied(_)) {
            self.selection = None;
        }
        Some(pending)
    }

    pub(super) fn find_saved(&self, png: &str) -> Option<Choice> {
        self.entries
            .iter()
            .position(|item| item.saved.png == png)
            .map(Choice::Saved)
    }

    pub fn selected_skin(&self) -> Option<&SavedSkin> {
        let Choice::Saved(index) = self.selection? else {
            return None;
        };
        self.entries.get(index).map(|entry| &entry.saved)
    }

    pub fn applying(&self) -> bool {
        matches!(self.pending, Some(Pending::Applied(_)))
    }

    fn saved_preview(&self, index: usize, slim: Option<bool>) -> Option<(String, Skin)> {
        let entry = self.entries.get(index)?;
        let mut skin = Skin::from_saved(&entry.saved)?;
        skin.slim = slim.unwrap_or(skin.slim);
        Some((entry.saved.name.clone(), skin))
    }

    pub fn clear(&mut self, cx: &mut App) {
        self.worn_png = None;
        self.worn_preset = None;
        self.picking = None;
        self.pending = None;
        self.selection = None;
        for entry in self.entries.drain(..) {
            cx.drop_image(entry.thumbnail, None);
        }
    }

    fn replace(&mut self, saved: &[SavedSkin], cx: &mut App) -> bool {
        if self
            .entries
            .iter()
            .map(|entry| &entry.saved)
            .eq(saved.iter())
        {
            return false;
        }
        let selected = self.selected_skin().map(|skin| skin.png.clone());
        let mut previous = std::mem::take(&mut self.entries);
        self.entries = saved
            .iter()
            .filter_map(|skin| entry(&mut previous, skin))
            .collect();
        for entry in previous {
            cx.drop_image(entry.thumbnail, None);
        }
        let Some(png) = selected else {
            return false;
        };
        self.selection = self.find_saved(&png);
        self.selection.is_none()
    }
}

fn entry(previous: &mut Vec<Entry>, skin: &SavedSkin) -> Option<Entry> {
    if let Some(index) = previous.iter().position(|item| item.saved == *skin) {
        return Some(previous.swap_remove(index));
    }
    Some(Entry {
        saved: skin.clone(),
        thumbnail: super::model::thumbnail(&Skin::from_saved(skin)?),
    })
}

impl AccountsPanel {
    pub(super) fn sync_library(&mut self, key: Option<AccountKey>, cx: &mut Context<'_, Self>) {
        let library = &mut self.appearance.library;
        if key != self.appearance.key {
            library.clear(cx);
        }
        let Some(snapshot) = &self.snapshot else {
            return;
        };
        let preview_removed = library.replace(snapshot.saved_skins(), cx);
        if preview_removed {
            self.appearance
                .studio
                .update(cx, |studio, cx| studio.cancel_preview(cx));
        }
    }

    pub(super) fn local_skin(&self, key: Option<AccountKey>) -> Skin {
        let id = key.map(AccountKey::id);
        if let Some(offline @ AccountId::Offline(_)) = id
            && let Some(mut skin) = self
                .snapshot
                .as_ref()
                .and_then(|s| s.offline_skin())
                .and_then(Skin::from_saved)
        {
            skin.slim = Skin::default_model(offline).0;
            return skin;
        }
        Skin::fallback(id)
    }

    pub(super) fn preview(
        &mut self,
        choice: Option<Choice>,
        slim: Option<bool>,
        cx: &mut Context<'_, Self>,
    ) {
        let current = self.appearance.studio.read(cx).arm_model();
        let slim = slim.or_else(|| self.offline_model());
        let selected = self.appearance.library.choose(choice, slim, current);
        self.appearance
            .studio
            .update(cx, |studio, cx| match selected {
                Some((name, skin)) => studio.preview(Some(name), skin, cx),
                None => studio.cancel_preview(cx),
            });
        cx.notify();
    }

    pub(super) fn import(&mut self, cx: &mut Context<'_, Self>) {
        let Some(key) = self.appearance.key else {
            return;
        };
        if self.controls_disabled() {
            return;
        }
        self.appearance
            .library
            .start_picker(|| Self::pick_skin_file(key, cx));
        cx.notify();
    }

    fn pick_skin_file(key: AccountKey, cx: &mut Context<'_, Self>) -> Task<()> {
        let picker = choose_file(tr(cx, "studio.import"), cx);
        let executor = cx.background_executor().clone();
        let invalid = tr(cx, "studio.invalid");
        cx.spawn(async move |panel, cx| {
            let result = texture::read_selection(picker.await, executor, invalid).await;
            panel
                .update(cx, |panel, cx| panel.imported(key, result, cx))
                .unwrap_or_else(|error| tracing::debug!(%error,"Account center closed"));
        })
    }

    fn imported(
        &mut self,
        key: AccountKey,
        result: Result<Option<SavedSkin>, String>,
        cx: &mut Context<'_, Self>,
    ) {
        if self.appearance.key != Some(key) || !self.appearance.library.finish_picker() {
            return;
        }
        match result {
            Ok(Some(skin)) => self.save_skin(skin, cx),
            Ok(None) => (),
            Err(error) => self.error = Some(error),
        }
        cx.notify();
    }

    fn save_skin(&mut self, skin: SavedSkin, cx: &mut Context<'_, Self>) {
        let pending = Pending::Imported(skin.png.clone());
        self.edit_skin(SkinEdit::Save(skin), pending, cx);
    }

    pub(super) fn skin_ready(&self) -> bool {
        self.appearance.lookup.is_none() && !self.appearance.lookup_failed
    }

    pub(super) fn save_current(&mut self, cx: &mut Context<'_, Self>) {
        if !self.skin_ready() {
            return;
        }
        let studio = self.appearance.studio.read(cx);
        match studio.save_applied() {
            Ok(skin) => self.edit_skin(SkinEdit::Save(skin), Pending::LibraryOnly, cx),
            Err(error) => {
                self.error = Some(error);
                cx.notify();
            }
        }
    }

    pub(super) fn remove_saved(
        &mut self,
        key: AccountKey,
        png: String,
        cx: &mut Context<'_, Self>,
    ) {
        if self.appearance.key == Some(key) {
            self.edit_skin(SkinEdit::Remove(png), Pending::LibraryOnly, cx);
        }
    }

    fn offline_model(&self) -> Option<bool> {
        let id = self.appearance.key?.id();
        (!id.is_online()).then(|| Skin::default_model(id).0)
    }

    pub(super) fn required_model(&self, cx: &App) -> Option<bool> {
        let slim = self.offline_model()?;
        (self.appearance.studio.read(cx).skin.slim != slim).then_some(slim)
    }

    pub(super) fn apply_preview(&mut self, reset: bool, cx: &mut Context<'_, Self>) {
        let Some(key) = self.appearance.key else {
            return;
        };
        let studio = self.appearance.studio.read(cx);
        if !self.skin_ready()
            || (!reset && (!studio.preview_changed() || self.required_model(cx).is_some()))
        {
            return;
        }
        let skin = studio.to_apply(reset, key);
        let previous = self.previous_skin(cx);
        match (skin, previous) {
            (Ok((next, skin)), Ok(previous)) => self.edit_skin(
                SkinEdit::Equip { skin, previous },
                Pending::Applied(next),
                cx,
            ),
            (Err(error), _) | (_, Err(error)) => {
                self.error = Some(error);
                cx.notify();
            }
        }
    }

    fn previous_skin(&self, cx: &App) -> Result<Option<SavedSkin>, String> {
        let studio = self.appearance.studio.read(cx);
        let Some(account) = self.selected() else {
            return Ok(None);
        };
        if !matches!(account.id(), AccountId::Microsoft(_))
            || self.appearance.library.worn().is_some()
        {
            return Ok(None);
        }
        studio.save_applied().map(Some)
    }

    pub(super) fn edit_skin(
        &mut self,
        edit: SkinEdit,
        pending: Pending,
        cx: &mut Context<'_, Self>,
    ) {
        let Some(key) = self.appearance.key else {
            return;
        };
        if self.controls_disabled() || self.appearance.library.choosing_file() {
            return;
        }
        self.change_accounts(
            Change::Skin {
                key,
                edit,
                proxy: self.proxy.clone(),
            },
            cx,
        );
        self.appearance.library.begin_edit(pending, self.working);
    }
}
