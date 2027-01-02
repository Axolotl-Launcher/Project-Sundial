// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::{RedactionCounts, Redactor};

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
fn custom_authorization_masks_the_whole_header_and_preserves_other_lines() {
    check_masking(&[
        (
            "Authorization: DPoP example\r\nstatus: ok",
            "Authorization: [redacted]\r\nstatus: ok",
        ),
        (
            "Proxy-Authorization: ApiKey example",
            "Proxy-Authorization: [redacted]",
        ),
        (
            "authorization=Custom\tfirst, second=third\nnext",
            "authorization=[redacted]\nnext",
        ),
        (
            r#"{"Authorization":"Custom first, second","status":401}"#,
            r#"{"Authorization":"[redacted]","status":401}"#,
        ),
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

#[test]
fn private_headers_and_passwords_are_removed_before_public_sharing() {
    check_masking(&[
        (
            "Cookie: session=first; auth=second\r\nstatus: ok",
            "Cookie: [redacted]\r\nstatus: ok",
        ),
        (
            "[net] Set-Cookie: session=first; Path=/",
            "[net] Set-Cookie: [redacted]",
        ),
        (
            r#"{"password":"two words","status":401}"#,
            r#"{"password":"[redacted]","status":401}"#,
        ),
        ("--password secret --demo", "--password [redacted] --demo"),
        ("token=example", "token=[redacted]"),
    ]);
    let redactor = Redactor::new().unwrap();
    assert!(redactor.is_credential_field("Cookie"));
    assert!(!redactor.is_credential_field("tokenCount"));
    assert_eq!(
        redactor.redact("CookieManager ready").0,
        "CookieManager ready"
    );
}

#[test]
fn combining_redaction_counts_never_wraps_or_stops_masking() {
    let mut total = RedactionCounts {
        tokens: u32::MAX - 1,
        user_paths: u32::MAX,
        ips: 0,
        player: 1,
    };
    let (masked, counts) = Redactor::new()
        .unwrap()
        .redact("token=one password=two /home/guest/mods 192.0.2.17");
    total.accumulate(counts);
    assert_eq!(
        masked,
        "token=[redacted] password=[redacted] [user-path]/mods [ip]"
    );
    assert_eq!(total.tokens, u32::MAX);
    assert_eq!(total.user_paths, u32::MAX);
    assert_eq!(total.ips, 1);
    assert_eq!(total.player, 1);
}
