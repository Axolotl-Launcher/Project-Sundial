// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Keep local skins with the owning Minecraft identity across account switches.
use axlauncher_network_spi::auth::AuthNetwork;
use axlauncher_spi::credentials::CredentialStore;
use axlauncher_worker::accounts::{SavedSkin, SkinEdit, Wardrobe};
use base64::{Engine as _, engine::general_purpose::STANDARD};

use super::{AccountError, AccountId, AccountKey, AccountService, LaunchIdentity, microsoft};

impl<S: CredentialStore> AccountService<S> {
    pub fn offline_player(
        &self,
        key: AccountKey,
    ) -> Result<(String, Option<Vec<u8>>), AccountError> {
        if key.id().is_online() {
            return Err(AccountError::Missing);
        }
        let root = self.file.read()?;
        let account = root.find(key)?;
        let skin = account
            .wardrobe
            .as_ref()
            .and_then(|library| library.offline.as_ref());
        Ok((account.name.clone(), skin.map(decode).transpose()?))
    }

    async fn microsoft_access(
        &self,
        key: AccountKey,
        network: &impl AuthNetwork,
    ) -> Result<String, AccountError> {
        if !matches!(key.id(), AccountId::Microsoft(_)) {
            return Err(AccountError::Missing);
        }
        self.file.read()?.selected_mut(key)?;
        let LaunchIdentity::Microsoft { access_token, .. } = self.resolve(key, network).await?
        else {
            return Err(AccountError::Missing);
        };
        self.file.read()?.selected_mut(key)?;
        Ok(access_token)
    }

    pub async fn capes(
        &self,
        key: AccountKey,
        network: &impl AuthNetwork,
    ) -> Result<Vec<axlauncher_worker::accounts::Cape>, AccountError> {
        let access = self.microsoft_access(key, network).await?;
        Ok(microsoft::capes(network, &access, key.id().uuid()).await?)
    }

    pub async fn edit_skin<N: AuthNetwork>(
        &self,
        key: AccountKey,
        edit: SkinEdit,
        network: impl FnOnce() -> Result<N, AccountError>,
    ) -> Result<(), AccountError> {
        match edit {
            SkinEdit::Cape(id) => {
                let client = network()?;
                let access = self.microsoft_access(key, &client).await?;
                microsoft::change_cape(&client, &access, id).await?;
                Ok(())
            }
            SkinEdit::Save(skin) => self.update_skins(key, |library| save(library, skin)),
            SkinEdit::Remove(png) => self.update_skins(key, |library| {
                library.saved.retain(|skin| skin.png != png);
                Ok(())
            }),
            SkinEdit::Equip { skin, previous } => self.equip(key, skin, previous, network).await,
        }
    }

    async fn equip<N: AuthNetwork>(
        &self,
        key: AccountKey,
        skin: Option<SavedSkin>,
        previous: Option<SavedSkin>,
        network: impl FnOnce() -> Result<N, AccountError>,
    ) -> Result<(), AccountError> {
        let png = skin.as_ref().map(decode).transpose()?;
        match key.id() {
            AccountId::Offline(_) => self.update_skins(key, |library| {
                library.offline = skin;
                Ok(())
            }),
            AccountId::Microsoft(_) => {
                let upload = png.zip(skin.map(|skin| skin.slim));
                self.equip_online(key, previous, upload, &network()?).await
            }
            AccountId::Yggdrasil { .. } => Err(AccountError::InvalidServer),
        }
    }

    fn update_skins(
        &self,
        key: AccountKey,
        edit: impl FnOnce(&mut Wardrobe) -> Result<(), AccountError>,
    ) -> Result<(), AccountError> {
        self.file.update(|root| {
            let account = root.selected_mut(key)?;
            edit(account.wardrobe.get_or_insert_default())
        })
    }

    async fn equip_online(
        &self,
        key: AccountKey,
        previous: Option<SavedSkin>,
        upload: Option<(Vec<u8>, bool)>,
        network: &impl AuthNetwork,
    ) -> Result<(), AccountError> {
        let access_token = self.microsoft_access(key, network).await?;
        // Preserve the old texture before the service replaces it, even if the reply is lost.
        if let Some(previous) = previous {
            self.update_skins(key, |library| save(library, previous))?;
        }
        microsoft::change_skin(network, &access_token, upload).await?;
        Ok(())
    }
}

fn save(library: &mut Wardrobe, skin: SavedSkin) -> Result<(), AccountError> {
    decode(&skin)?;
    library.saved.retain(|item| item.png != skin.png);
    if library.saved.len() >= 256 {
        return Err(AccountError::SkinLimit);
    }
    library.saved.insert(0, skin);
    Ok(())
}

fn decode(skin: &SavedSkin) -> Result<Vec<u8>, AccountError> {
    if skin.png.len() > 32768
        || skin.name.is_empty()
        || skin.name.len() > 256
        || skin.name.chars().any(char::is_control)
    {
        return Err(AccountError::InvalidSkin);
    }
    let bytes = STANDARD
        .decode(&skin.png)
        .map_err(|_| AccountError::InvalidSkin)?;
    if !bytes.starts_with(b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x40\0\0\0")
        || !matches!(bytes.get(23), Some(64 | 32))
    {
        return Err(AccountError::InvalidSkin);
    }
    Ok(bytes)
}
