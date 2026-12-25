// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use sha2::{Digest, Sha256};
use url::Url;

const TOKEN: &str = r#"{"code":200,"access_token":"shimu-secret","token_type":"Bearer","expires_in":3600,"user":{"userId":88,"userName":"Builder"}}"#;
const PROFILE: &str = r#"{"code":200,"user":{"userId":88,"userName":"New Name"}}"#;
const REDIRECT: &str = "axolotl://oauth/callback";

struct Shimu {
    challenge: Option<String>,
    status: u16,
    reply: &'static str,
}
impl AuthNetwork for Shimu {
    async fn send(&self, request: Request<'_>) -> Result<Response, TransportError> {
        assert!(!request.is_minecraft_service());
        assert_eq!(request.response_limit(), Some(65536));
        assert_eq!(request.timeout(), Some(Duration::from_secs(15)));
        if let Some(challenge) = &self.challenge {
            assert_eq!(request.url, "https://www.mcimg.com/shimu/api/oauth/token");
            assert!(request.bearer.is_none());
            check_challenge(&request, challenge);
        } else {
            assert_eq!(request.url, "https://www.mcimg.com/shimu/getInfo");
            assert_eq!(request.bearer, Some("shimu-secret"));
            assert!(request.body().is_none());
        }
        Ok(Response::new(self.status, self.reply.as_bytes().to_vec()))
    }
}

fn check_challenge(request: &Request<'_>, challenge: &str) {
    let Some(Body::Form(body)) = request.body() else {
        panic!()
    };
    let form: HashMap<_, _> = url::form_urlencoded::parse(body.as_bytes()).collect();
    assert_eq!(form["client_id"], "axolotl");
    assert_eq!(form["redirect_uri"], REDIRECT);
    assert_eq!(form["code"], "one+use");
    let verifier = &form["code_verifier"];
    assert!((43..=128).contains(&verifier.len()));
    assert_eq!(
        URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes())),
        challenge
    );
}

async fn begin(service: &Service<'_>) -> (Authorization, String, Shimu) {
    let Outcome::Browser(auth) = apply(service, Command::Begin(Provider::Shimu)).await else {
        panic!()
    };
    let url = Url::parse(auth.url()).unwrap();
    assert_eq!(url.origin().ascii_serialization(), "https://www.mcimg.com");
    assert_eq!(url.path(), "/oauth/authorize");
    let params: HashMap<_, _> = url.query_pairs().collect();
    assert_eq!(params["scope"], "user:info");
    assert_eq!(params["redirect_uri"], REDIRECT);
    assert_eq!(params["code_challenge_method"], "S256");
    assert_eq!(params["response_type"], "code");
    assert!(!format!("{auth:?}").contains(params["state"].as_ref()));
    let link = format!("{REDIRECT}?state={}&code=one%2Buse", params["state"]);
    let network = Shimu {
        challenge: Some(params["code_challenge"].to_string()),
        status: 200,
        reply: TOKEN,
    };
    (auth, link, network)
}

async fn verify(service: &Service<'_>, auto: bool) -> AttemptId {
    let (auth, link, network) = begin(service).await;
    let cancel = SignInCommit::default();
    let wait = service.external(Command::Wait(auth.attempt), &network, &cancel);
    let submit = async {
        if auto {
            assert!(forward_callback(&link));
        } else {
            assert!(auth.submit(&link));
        }
    };
    // Start listening before submission so a manual link cancels a pending receive.
    let (result, ()) =
        tokio::join!(biased; tokio::time::timeout(Duration::from_secs(4), wait), submit);
    let (result, changed) = result.unwrap().unwrap();
    assert!(!changed);
    assert!(matches!(result,Outcome::Review{ref name,..} if name=="Builder"));
    assert!(!format!("{result:?}").contains("shimu-secret"));
    assert!(!forward_callback(&link));
    assert!(!auth.submit(&link));
    assert_eq!(
        service
            .external(
                Command::Wait(auth.attempt),
                &network,
                &SignInCommit::default()
            )
            .await,
        Err(Failure::Changed)
    );
    auth.attempt
}

async fn shimu(service: &Service<'_>) -> Connection {
    let Outcome::Connections([_, second]) = apply(service, Command::List).await else {
        panic!()
    };
    second
}

#[tokio::test]
async fn protocol_callback_persists_only_after_consent_and_keeps_sakura_separate() {
    let root = TempRoot::new();
    let store = CredentialMemory::default();
    let service = open(&root, &store);
    let sakura = connect(&service).await;
    let _room = axlauncher_storage::rooms::Lease::sakura(&service.file.paths).unwrap();
    let id = verify(&service, true).await;
    assert_eq!(shimu(&service).await.status, Status::Disconnected);
    assert_eq!(store.values.lock().unwrap().len(), 1);
    apply(&service, Command::Confirm(id)).await;
    let saved = shimu(&open(&root, &store)).await;
    assert_eq!(saved.name.as_deref(), Some("Builder"));
    assert_eq!(saved.status, Status::Connected);
    assert_eq!(saved.id.unwrap().provider(), Provider::Shimu);
    assert_eq!(store.values.lock().unwrap().len(), 2);
    let document = std::fs::read_to_string(service.file.paths.document()).unwrap();
    assert!(!document.contains("shimu-secret"));
    assert!(!document.contains("one+use"));
    apply(&service, Command::Disconnect(saved.id.unwrap())).await;
    assert_eq!(current(&service).await.id, Some(sakura));
    assert_eq!(store.values.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn manual_link_preserves_expiry_and_unauthorized_checks_require_reconnection() {
    let root = TempRoot::new();
    let store = CredentialMemory::default();
    let service = open(&root, &store);
    let id = verify(&service, false).await;
    apply(&service, Command::Confirm(id)).await;
    let expires = || {
        service
            .file
            .read()
            .unwrap()
            .external
            .shimu
            .unwrap()
            .expires
            .unwrap()
    };
    let deadline = expires();
    for (status, expected) in [(200, Status::Connected), (401, Status::Expired)] {
        let network = Shimu {
            challenge: None,
            status,
            reply: PROFILE,
        };
        let check = Command::Check(shimu(&service).await.id.unwrap());
        let (_, changed) = service
            .external(check, &network, &SignInCommit::default())
            .await
            .unwrap();
        assert!(changed);
        let connection = shimu(&service).await;
        assert_eq!(connection.name.as_deref(), Some("New Name"));
        assert_eq!(connection.status, expected);
        assert_eq!(expires(), if status == 200 { deadline } else { 0 });
    }
}

#[tokio::test]
async fn invalid_stale_and_denied_links_never_reach_the_network() {
    let root = TempRoot::new();
    let store = CredentialMemory::default();
    let service = open(&root, &store);
    let (old, stale, _) = begin(&service).await;
    let (auth, link, _) = begin(&service).await;
    assert!(!old.submit(&stale));
    for invalid in [
        stale,
        format!("{link}&state=x"),
        format!("{link}&code=y"),
        format!("{link}&error=denied"),
        format!("{link}#extra"),
        link.replace("oauth/", "oauth:123/"),
        link.replace("oauth/", "user@oauth/"),
        link.replace("callback?", "callback/../callback?"),
        link.replace("one%2Buse", "%0A"),
    ] {
        assert!(!auth.submit(&invalid));
        assert!(!forward_callback(&invalid));
    }
    assert!(auth.submit(&link.replace("code=one%2Buse", "error=access_denied")));
    assert_eq!(
        service
            .external(
                Command::Wait(auth.attempt),
                &Fixture(0, ""),
                &SignInCommit::default()
            )
            .await,
        Err(Failure::Denied)
    );
    assert!(!service.file.paths.document().exists());
}

#[tokio::test]
async fn locked_keyring_and_superseded_prompts_cannot_replace_the_saved_grant() {
    let root = TempRoot::new();
    let store = CredentialMemory::default();
    let service = open(&root, &store);
    let before = verify(&service, false).await;
    let other = open(&root, &store);
    let saved = verify(&other, false).await;
    apply(&other, Command::Confirm(saved)).await;
    let original = shimu(&other).await.id;
    assert_eq!(
        service
            .external(
                Command::Confirm(before),
                &Fixture(0, ""),
                &SignInCommit::default()
            )
            .await,
        Err(Failure::Changed)
    );
    let temporary = verify(&service, false).await;
    store.fail_write.store(true, Ordering::Relaxed);
    assert_eq!(
        apply(&service, Command::Confirm(temporary)).await,
        Outcome::OfferTemporary(temporary)
    );
    apply(&service, Command::Temporary(temporary)).await;
    let connection = shimu(&service).await;
    assert!(connection.temporary);
    apply(&service, Command::Disconnect(connection.id.unwrap())).await;
    assert_eq!(shimu(&service).await.id, original);
}

#[tokio::test]
async fn rejected_exchange_and_cancellation_preserve_the_previous_connection() {
    let root = TempRoot::new();
    let store = CredentialMemory::default();
    let service = open(&root, &store);
    let saved = verify(&service, false).await;
    apply(&service, Command::Confirm(saved)).await;
    let original = shimu(&service).await;
    let (auth, link, mut network) = begin(&service).await;
    network.reply = r#"{"code":200,"access_token":"bad","token_type":"Bearer","expires_in":0,"user":{"userId":88,"userName":"Builder"}}"#;
    assert!(auth.submit(&link));
    assert_eq!(
        service
            .external(
                Command::Wait(auth.attempt),
                &network,
                &SignInCommit::default()
            )
            .await,
        Err(Failure::Unavailable)
    );
    let (auth, link, _) = begin(&service).await;
    apply(&service, Command::Cancel(auth.attempt)).await;
    assert!(!forward_callback(&link));
    assert!(!auth.submit(&link));
    assert_eq!(shimu(&service).await, original);
}
