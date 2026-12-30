// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Public-client OAuth. The verifier and tokens never cross the account boundary.
use crate::external::{AttemptId, Authorization, Failure, REDIRECT, Reply, parse};
use axlauncher_network_spi::auth::{ApiKey, AuthNetwork, Body, Request};
use axlauncher_storage::protocol::{self, Inbox};
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::time::Duration;
use tokio::sync::mpsc;
use url::Url;
use uuid::Uuid;

/// Timeout for Shimu account requests.
const REQUEST_TIMEOUT: std::time::Duration = Duration::from_secs(15);

const CLIENT: &str = "axolotl";
const TOKEN: &str = "https://www.mcimg.com/shimu/api/oauth/token";
const PROFILE: &str = "https://www.mcimg.com/shimu/getInfo";
const AUTHORIZE: &str = "https://www.mcimg.com/oauth/authorize";
pub(crate) struct Login {
    state: Uuid,
    verifier: String,
    inbox: Option<Inbox>,
    manual: mpsc::Receiver<Reply>,
}

impl Login {
    pub(crate) fn begin(attempt: AttemptId) -> Result<(Self, Authorization), Failure> {
        let state = Uuid::new_v4();
        let verifier = format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple());
        let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
        let mut url = Url::parse(AUTHORIZE).map_err(|_| Failure::Unavailable)?;
        url.query_pairs_mut().extend_pairs([
            ("client_id", CLIENT),
            ("redirect_uri", REDIRECT),
            ("response_type", "code"),
            ("scope", "user:info"),
            ("state", &state.to_string()),
            ("code_challenge", &challenge),
            ("code_challenge_method", "S256"),
        ]);
        let inbox = Inbox::bind(state)
            .map_err(|_| {
                tracing::warn!(
                    "Automatic callback unavailable. Paste the sign-in link to continue."
                );
            })
            .ok();
        let (auth, manual) = Authorization::new(attempt, state, url);
        Ok((
            Self {
                state,
                verifier,
                inbox,
                manual,
            },
            auth,
        ))
    }

    async fn code(&mut self) -> Reply {
        if let Some(mut inbox) = self.inbox.take() {
            tokio::select! {
                manual = self.manual.recv() => return manual.ok_or(Failure::Changed)?,
                reply = receive(&mut inbox,self.state) => match reply {
                    Ok(reply) => return reply,
                    Err(_) => tracing::warn!("Could not receive the automatic callback"),
                }
            }
        }
        self.manual.recv().await.ok_or(Failure::Changed)?
    }

    pub(crate) async fn exchange(
        mut self,
        network: &impl AuthNetwork,
    ) -> Result<Verified, Failure> {
        let code = self.code().await?;
        self.manual.close();
        let body = url::form_urlencoded::Serializer::new(String::new())
            .extend_pairs([
                ("client_id", CLIENT),
                ("redirect_uri", REDIRECT),
                ("code", &code),
                ("code_verifier", &self.verifier),
            ])
            .finish();
        let request = Request::new(TOKEN, "Axolotl-2.0").with_body(Body::Form(body));
        let token: Token = send(network, request).await?;
        let key = ApiKey::new(&token.access_token).ok_or(Failure::Unavailable)?;
        if token.code != 200
            || !token.token_type.eq_ignore_ascii_case("bearer")
            || token.expires_in == 0
            || token.access_token.len() > 4096
        {
            return Err(Failure::Unavailable);
        }
        let user = token.user.validate(&key)?;
        Ok(Verified {
            key,
            user,
            lifetime: token.expires_in,
        })
    }
}

async fn receive(inbox: &mut Inbox, expected: Uuid) -> std::io::Result<Reply> {
    let mut buffer = [0; protocol::MAX_LINK + 1];
    loop {
        let count = inbox.receive(&mut buffer).await?;
        if let Ok(link) = std::str::from_utf8(&buffer[..count])
            && let Some((state, reply)) = parse(link)
            && state == expected
        {
            return Ok(reply);
        }
    }
}

pub(crate) struct Verified {
    pub key: ApiKey,
    pub user: User,
    pub lifetime: u64,
}

#[derive(Deserialize)]
struct Token {
    code: u16,
    access_token: String,
    token_type: String,
    expires_in: u64,
    user: User,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct User {
    pub user_id: u64,
    pub user_name: String,
}

impl User {
    fn validate(self, key: &ApiKey) -> Result<Self, Failure> {
        let name = &self.user_name;
        if self.user_id == 0
            || name.trim().is_empty()
            || name.len() > 256
            || name.chars().any(char::is_control)
            || name.contains(key.expose_secret())
        {
            return Err(Failure::Unavailable);
        }
        Ok(self)
    }
}

pub(crate) async fn profile(network: &impl AuthNetwork, key: &ApiKey) -> Result<User, Failure> {
    #[derive(Deserialize)]
    struct Profile {
        code: u16,
        user: Option<User>,
    }
    let request = Request::new(PROFILE, "Axolotl-2.0").with_bearer(key.expose_secret());
    let profile: Profile = send(network, request).await?;
    match profile.code {
        200 => profile.user.ok_or(Failure::Unavailable)?.validate(key),
        401 => Err(Failure::InvalidKey),
        _ => Err(Failure::Unavailable),
    }
}

async fn send<T: serde::de::DeserializeOwned>(
    network: &impl AuthNetwork,
    request: Request<'_>,
) -> Result<T, Failure> {
    let response = network
        .send(
            request
                .with_timeout(REQUEST_TIMEOUT)
                .with_response_limit(64 * 1024),
        )
        .await
        .map_err(|_| Failure::Unavailable)?;
    match response.status {
        200 => serde_json::from_slice(&response.body).map_err(|_| Failure::Unavailable),
        401 => Err(Failure::InvalidKey),
        _ => Err(Failure::Unavailable),
    }
}
