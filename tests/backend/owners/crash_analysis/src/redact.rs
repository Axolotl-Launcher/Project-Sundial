// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::Redactor;

#[test]
fn logs_mask_http_authorization_and_token_fields_before_copy_or_upload() {
    check_masking(&[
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
    ]);
}

#[test]
fn complete_credential_values_are_masked_without_swallowing_neighboring_fields() {
    check_masking(&[
        (
            "Authorization: token example",
            "Authorization: token [redacted]",
        ),
        (
            "Proxy-Authorization: Negotiate example",
            "Proxy-Authorization: Negotiate [redacted]",
        ),
        (
            r#"{"authorization":"example"}"#,
            r#"{"authorization":"[redacted]"}"#,
        ),
        (
            r#"{"accessToken":"Bearer example"}"#,
            r#"{"accessToken":"[redacted]"}"#,
        ),
        (
            r#"{"clientSecret":"quoted \"value\", next","code":401}"#,
            r#"{"clientSecret":"[redacted]","code":401}"#,
        ),
        (
            "client_secret='a, b;c' next",
            "client_secret='[redacted]' next",
        ),
        (
            r#"--accessToken "with spaces" --demo"#,
            r#"--accessToken "[redacted]" --demo"#,
        ),
        (
            r#"Authorization: Bearer "one two,three""#,
            "Authorization: Bearer [redacted]",
        ),
        (
            r#"{"Authorization":"token a,b","other":"value"}"#,
            r#"{"Authorization":"token [redacted]","other":"value"}"#,
        ),
    ]);
}

fn check_masking(cases: &[(&str, &str)]) {
    let redactor = Redactor::new().unwrap();
    for &(original, expected) in cases {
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
