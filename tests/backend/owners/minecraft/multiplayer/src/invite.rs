// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn provider_and_password_are_unambiguous() {
    let code = "U/YNZE-U61D-2206-HXRG";
    assert_eq!(Invite::parse(code, "").unwrap().destination(), code);
    let invite = Invite::parse("etc#u/ynze-u6id-22o6-hxrg", "").unwrap();
    assert_eq!(invite.destination(), code);
    assert!(matches!(invite, Invite::Terracotta { unknown: true, .. }));
    let address = "node.natfrp.io:31415";
    let full = format!("{address}#{code}");
    assert_eq!(Invite::parse(&full, "").unwrap().destination(), address);
    assert!(Invite::parse(&full, "secret").is_err());
    assert!(Invite::parse(address, "secret").is_ok());
}

#[test]
fn sakura_codes_carry_one_endpoint_and_an_optional_private_password() {
    for (raw, code, password) in [
        (
            "node.natfrp.io:31415",
            "S/bm9kZS5uYXRmcnAuaW86MzE0MTU",
            None,
        ),
        (
            "node.natfrp.io:31415#pw?~",
            "S/bm9kZS5uYXRmcnAuaW86MzE0MTUjcHc_fg",
            Some("pw?~"),
        ),
    ] {
        assert_eq!(Invite::sakura_code(raw), code);
        let invite = Invite::parse(code, "").unwrap();
        assert_eq!(invite.destination(), "node.natfrp.io:31415");
        assert!(matches!(
            invite, Invite::Sakura { password: pw, .. } if pw.as_deref() == password
        ));
        assert!(Invite::parse(code, "extra").is_err());
        for suffix in ["=", "#extra", ":30000"] {
            assert!(Invite::parse(&format!("{code}{suffix}"), "").is_err());
        }
    }
}

#[test]
fn sakura_envelopes_reject_other_providers_and_invalid_endpoints() {
    let nested = Invite::sakura_code("node.natfrp.io:31415");
    for payload in [
        "",
        &nested,
        "U/YNZE-U61D-2206-HXRG",
        "et1#U/YNZE-U61D-2206-HXRG",
        "node.natfrp.io",
        "https://node.natfrp.io:31415",
        "127.0.0.1:31415",
        "node.natfrp.io:0",
        "node.natfrp.io:65536",
        "node.natfrp.io:31415#",
        "node.natfrp.io:31415#one#two",
        "node.natfrp.io:31415#pw\n",
        " node.natfrp.io:31415",
    ] {
        assert!(matches!(
            Invite::parse(&Invite::sakura_code(payload), ""),
            Err(Failure::Invite)
        ));
    }
    for invalid in ["S/_w", "S/a", "S/+/", "S/%%"] {
        assert!(Invite::parse(invalid, "").is_err());
    }
}

#[test]
fn the_code_limit_accounts_for_base64_expansion() {
    let label = "a".repeat(63);
    let address = format!("{label}.{label}.{label}.natfrp.io:65535");
    let raw = format!("{address}#{}", "x".repeat(96));
    let code = Invite::sakura_code(&raw);
    assert!(code.len() > INVITE_LIMIT);
    assert_eq!(Invite::parse(&code, "").unwrap().destination(), address);
    assert!(Invite::parse(&Invite::sakura_code(&format!("{raw}x")), "").is_err());
    let oversized = format!("{code}{}", " ".repeat(SAKURA_CODE_LIMIT));
    assert!(Invite::parse(&oversized, "").is_err());
}

#[test]
fn malformed_or_ambiguous_invites_are_rejected_locally() {
    for bad in [
        "U/YNZE-U61D-2206-HXRH",
        "U/0000-0000-0000-0000#pw",
        "xx#other#code",
        "a.b:0",
        "a.b:65536",
        "a.b:+5",
        "https://host:45",
        "a@host:345",
        "host:445#pw",
        "a.b:42\n",
        "a.b:3#",
        "127.0.0.1:3",
        "a.b:44/path",
    ] {
        assert!(Invite::parse(bad, "").is_err(), "{bad}");
    }
}

#[test]
fn protected_codes_bind_the_password_to_a_single_certificate() {
    let digest = [0xff; 32];
    let pin = URL_SAFE_NO_PAD.encode(digest);
    let endpoint = "frp-oil.com:25565";
    let code = Invite::sakura_code(&format!("{endpoint}#sample#{pin}"));
    let invite = Invite::parse(&code, "").unwrap();
    assert_eq!(invite.destination(), endpoint);
    assert!(matches!(invite, Invite::Sakura {
        password: Some(pw), pin: Some(parsed), ..
    } if parsed == digest && pw == "sample"));
    for invalid in [
        "sample#",
        "sample#wrong",
        &format!("#{pin}"),
        &format!("pw#{pin}="),
        &format!("pw#{pin}#{pin}"),
    ] {
        let code = Invite::sakura_code(&format!("{endpoint}#{invalid}"));
        assert!(Invite::parse(&code, "").is_err());
    }
}
