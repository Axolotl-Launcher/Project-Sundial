// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::Redactor;

#[test]
fn logs_mask_http_authorization_and_token_fields_before_copy_or_upload() {
    let redactor = Redactor::new().unwrap();
    for (original, expected) in [
        (
            "Authorization: Bearer demo-credential",
            "Authorization: Bearer [redacted]",
        ),
        (
            "Proxy-Authorization: basic example==",
            "Proxy-Authorization: basic [redacted]",
        ),
        (
            r#"{"Authorization":"Bearer example"}"#,
            r#"{"Authorization":"Bearer [redacted]"}"#,
        ),
        (
            r#"{"refresh_token":"example"}"#,
            r#"{"refresh_token":"[redacted]"}"#,
        ),
        ("X-API-Key: example", "X-API-Key: [redacted]"),
        (
            "Authorization: XBL3.0 x=sample-user;sample-token",
            "Authorization: XBL3.0 [redacted]",
        ),
        (
            r#"{"xtoken":"XBL3.0 x=sample-user;sample-token"}"#,
            r#"{"xtoken":"[redacted]"}"#,
        ),
        ("client_secret='example'", "client_secret='[redacted]'"),
        ("?access_token=example&state=ok", "?access_token=[redacted]"),
        ("id_token=example", "id_token=[redacted]"),
        ("--accessToken token&suffix}", "--accessToken [redacted]"),
    ] {
        let (clean, counts) = redactor.redact(original);
        assert_eq!(clean, expected);
        assert_eq!(counts.tokens, 1);
        let (again, repeated) = redactor.redact(&clean);
        assert_eq!(again, clean);
        assert_eq!(repeated.tokens, 0);
    }
}

#[test]
fn redaction_retains_line_breaks_and_non_secret_diagnostic_text() {
    let redactor = Redactor::new().unwrap();
    let text = "[main/INFO] Loaded accessTokenHandler v1.20.3\r\n401 Authorization failed\n\n--accessToken\nexample\n";
    assert_eq!(
        redactor.redact(text).0,
        text.replace("example", "[redacted]")
    );
}
