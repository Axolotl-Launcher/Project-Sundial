// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use crate::{Secret, redact, redact_url};

#[test]
fn borrowed_and_owned_secrets_never_format_their_value() {
    let borrowed = redact("token-from-environment");
    let owned = Secret::new("token-from-file".to_owned());

    assert_eq!(format!("{borrowed}"), "[REDACTED]");
    assert_eq!(format!("{borrowed:?}"), "[REDACTED]");
    assert_eq!(format!("{owned}"), "[REDACTED]");
    assert_eq!(format!("{owned:?}"), "[REDACTED]");
    assert_eq!(owned.expose(), "token-from-file");
}

#[test]
fn url_summary_omits_user_info_path_query_and_fragment() {
    let url = "https://user:url-credential-fixture@example.com:8443/private/token?api_key=query-value#fragment";
    let rendered = format!("{}", redact_url(url));

    assert_eq!(rendered, "https://example.com:8443");
    assert!(!rendered.contains("user"));
    assert!(!rendered.contains("url-credential-fixture"));
    assert!(!rendered.contains("private"));
    assert!(!rendered.contains("api_key"));
    assert!(!rendered.contains("query-value"));
    assert!(!rendered.contains("fragment"));
}

#[test]
fn invalid_urls_do_not_echo_the_input() {
    let rendered = format!("{}", redact_url("not a url with secret"));
    assert_eq!(rendered, "<invalid-url>");
    assert!(!rendered.contains("secret"));
}

fn capture_drop_diagnostics() -> String {
    use tracing_subscriber::prelude::*;

    let output = tempfile::NamedTempFile::new().unwrap();
    let subscriber = tracing_subscriber::registry()
        .with(super::DropPrivacy)
        .with(tracing_subscriber::fmt::layer().with_writer(output.reopen().unwrap()));
    tracing::subscriber::with_default(subscriber, || {
        let url = url::Url::parse("https://example.org/private-example").unwrap();
        tracing::error!("Failed turn {url:?} into a file path");
        tracing::error!("unrelated error");
    });
    std::fs::read_to_string(output.path()).unwrap()
}

#[test]
fn drop_diagnostic_keeps_unrelated_errors() {
    assert!(capture_drop_diagnostics().contains("unrelated error"));
}

#[test]
fn drop_diagnostic_hides_private_urls() {
    let text = capture_drop_diagnostics();
    assert!(text.contains("unrelated error"));
    assert!(!text.contains("private-example"));
}
