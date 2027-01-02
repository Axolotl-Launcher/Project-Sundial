// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use axlauncher_network_spi::auth::Method;
use std::sync::Mutex;

struct Fake {
    replies: Mutex<std::collections::VecDeque<Response>>,
    calls: Mutex<Vec<(Method, bool, Option<String>)>>,
}
impl AuthNetwork for Fake {
    async fn send(&self, request: Request<'_>) -> Result<Response, TransportError> {
        let method = request.method();
        let body = match request.body() {
            Some(Body::GzipJson(body)) => Some(body.clone()),
            _ => None,
        };
        let gzip = body.is_some();
        self.calls.lock().unwrap().push((method, gzip, body));
        Ok(self.replies.lock().unwrap().pop_front().unwrap())
    }
}
fn client(replies: Vec<Response>) -> LogShare<Fake> {
    LogShare::new(Fake {
        replies: Mutex::new(replies.into()),
        calls: Mutex::new(Vec::new()),
    })
}
fn upload() -> Upload {
    Upload {
        files: vec![UploadFile {
            name: "console.log".into(),
            content: "redacted".into(),
        }],
        metadata: Vec::new(),
        source: "axolotl/test".into(),
    }
}
fn uploaded(host: &str, dedup: bool) -> Response {
    Response::new(200, format!(r#"{{"success":true,"id":"abcdef","url":"https://{host}/abcdef","deduplicated":{dedup},"token":"secret-token"}}"#).into_bytes())
}

#[tokio::test]
async fn upload_uses_gzip_and_deduplication_discards_the_delete_token() {
    let client = client(vec![uploaded("logshare.cn", true)]);
    let uploaded = client.upload(&upload()).await.unwrap();
    assert!(uploaded.token.is_none());
    let calls = client.network.calls.lock().unwrap();
    assert!(calls[0].0 == Method::Post && calls[0].1);
    let body: serde_json::Value = serde_json::from_str(calls[0].2.as_deref().unwrap()).unwrap();
    assert_eq!(body["files"][0]["name"], "console.log");
}

#[tokio::test]
async fn foreign_urls_are_rejected_and_rate_limits_are_retried() {
    let client = client(vec![uploaded("attacker.invalid", false)]);
    assert!(matches!(
        client.upload(&upload()).await,
        Err(LogShareError::InvalidResponse)
    ));
    let mut limited = Response::new(429, Vec::new());
    limited.retry_after_seconds = Some(0);
    let client = self::client(vec![limited, uploaded("logshare.cn", false)]);
    let result = client.upload(&upload()).await.unwrap();
    assert_eq!(client.network.calls.lock().unwrap().len(), 2);
    assert!(!format!("{:?}", result.token).contains("secret-token"));
}

#[tokio::test]
async fn deletion_preserves_partial_success_and_rejects_all_failed_requests() {
    let client = client(vec![Response::new(200, br#"{"success":true,"deleted":["a"],"failed":[{"id":"b","message":"denied","code":403}]}"#.to_vec()), Response::new(400, br#"{"success":false,"error":"all failed"}"#.to_vec())]);
    let token: DeleteToken = serde_json::from_str("\"secret\"").unwrap();
    let ids = [LogId::new("a").unwrap(), LogId::new("b").unwrap()];
    assert_eq!(
        client.delete(&token, &ids).await.unwrap().deleted,
        vec![ids[0].clone()]
    );
    assert!(matches!(
        client.delete(&token, &ids).await,
        Err(LogShareError::Rejected { code: 400, .. })
    ));
    assert!(client.network.calls.lock().unwrap()[0].0 == Method::Delete);
}

#[test]
fn upload_validation_rejects_duplicate_files_and_untrusted_ids() {
    let mut upload = upload();
    upload.files.push(UploadFile {
        name: "console.log".into(),
        content: String::new(),
    });
    assert!(validate(&upload).is_err());
    assert!(LogId::new("../foreign").is_none());
}

#[tokio::test]
async fn unavailable_service_retries_twice_with_bounded_backoff() {
    let unavailable = || {
        let mut response = Response::new(503, Vec::new());
        response.retry_after_seconds = Some(600);
        response
    };
    assert_eq!(retry_delay(&unavailable(), 0), Some(Duration::from_secs(1)));
    assert_eq!(retry_delay(&unavailable(), 1), Some(Duration::from_secs(2)));
    assert_eq!(retry_delay(&unavailable(), 2), None);
    let client = client(vec![unavailable(), unavailable(), unavailable()]);
    assert!(matches!(
        client.limits().await,
        Err(LogShareError::Unavailable(503))
    ));
    assert_eq!(client.network.calls.lock().unwrap().len(), 3);
}

struct McLogs;
impl AuthNetwork for McLogs {
    async fn send(&self, request: Request<'_>) -> Result<Response, TransportError> {
        assert_eq!(request.timeout(), Some(Duration::from_secs(30)));
        if request.method() == Method::Delete {
            assert_eq!(request.url, "https://api.mclo.gs/1/log/abcdef");
            assert_eq!(request.bearer, Some("secret-token"));
            return Ok(Response::new(200, br#"{"success":true}"#.to_vec()));
        }
        assert!(request.method() == Method::Post);
        assert_eq!(request.url, "https://api.mclo.gs/1/log");
        assert!(request.bearer.is_none());
        let Some(Body::Json(body)) = request.body() else {
            panic!("expected JSON")
        };
        assert_eq!(body, r#"{"content":"[redacted]"}"#);
        Ok(uploaded("mclo.gs", false))
    }
}

#[tokio::test]
async fn mclogs_uses_one_public_log_and_scopes_its_delete_token() {
    let client = LogShare::new(McLogs);
    let record = client.upload_mclogs("[redacted]").await.unwrap();
    client
        .delete_mclogs(record.token.as_ref().unwrap(), &record.id)
        .await
        .unwrap();
}

#[tokio::test]
async fn mclogs_rejects_foreign_links_and_oversized_or_empty_logs() {
    let client = client(vec![uploaded("logshare.cn", false)]);
    assert!(client.upload_mclogs("   ").await.is_err());
    assert!(client.upload_mclogs(&"a\n".repeat(25_001)).await.is_err());
    assert!(matches!(
        client.upload_mclogs("log").await,
        Err(LogShareError::InvalidResponse)
    ));
    assert_eq!(client.network.calls.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn mclogs_does_not_repeat_public_posts_or_keep_shared_delete_tokens() {
    let client = client(vec![
        Response::new(503, Vec::new()),
        uploaded("mclo.gs", true),
    ]);
    assert!(matches!(
        client.upload_mclogs("log").await,
        Err(LogShareError::Unavailable(503))
    ));
    assert_eq!(client.network.calls.lock().unwrap().len(), 1);
    let duplicate = client.upload_mclogs("log").await.unwrap();
    assert!(duplicate.token.is_none());
}
