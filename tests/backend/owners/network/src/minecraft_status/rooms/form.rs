// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

const PANEL: &str = r#"
<title>SakuraFrp 访问认证</title>
<form method="POST" action="/">
  <input type="hidden" name="csrf" value="a+b&amp;c=">
  <input type="hidden" value="opaque/ip" name="ip">
  <input name="pw" type="password">
  <input name="persist_auth" type="checkbox">
</form>"#;

#[test]
fn submits_only_the_challenge_and_the_supplied_password() {
    let expected = "csrf=a%2Bb%26c%3D&ip=opaque%2Fip&pw=p%2B%26%3D%25";
    assert_eq!(
        authorization(PANEL.as_bytes(), "p+&=%").as_deref(),
        Some(expected)
    );
    let compact = PANEL
        .replace("SakuraFrp", "Sakura Frp")
        .replace(r#"<input name="persist_auth" type="checkbox">"#, "")
        .replace('"', "'");
    assert_eq!(
        authorization(compact.as_bytes(), "p+&=%").as_deref(),
        Some(expected)
    );
}

#[test]
fn missing_fields_and_ambiguous_forms_never_get_a_password() {
    for name in ["csrf", "ip", "pw"] {
        let missing = PANEL.replace(&format!(r#"name="{name}""#), "");
        assert!(authorization(missing.as_bytes(), "guest").is_none());
        let duplicate = PANEL.replace("</form>", &format!(r#"<input name="{name}"></form>"#));
        assert!(authorization(duplicate.as_bytes(), "guest").is_none());
    }
    for invalid in [
        r#"<form name="pw">"#.into(),
        PANEL.repeat(2),
        PANEL.replace("SakuraFrp", "Other"),
        PANEL.replace(
            "<title>SakuraFrp 访问认证</title>",
            "<script>SakuraFrp</script>",
        ),
        PANEL.replace("</form>", ""),
        PANEL.replace("POST", "GET"),
        PANEL.replace(r#"action="/""#, r#"action="//other.example/""#),
        PANEL.replace(r#"name="ip""#, r#"name="ip" name="pw""#),
        PANEL.replace("opaque/ip", ""),
        PANEL.replace("opaque/ip", "&#10;"),
        PANEL.replace("opaque/ip", &"x".repeat(1025)),
        PANEL.replace("opaque/ip", " "),
        PANEL.replace(r#"name="csrf""#, r#"name="csrf" form="another""#),
        format!("<!-- {PANEL} -->"),
        format!("<script>{PANEL}</script>"),
    ] {
        assert!(authorization(invalid.as_bytes(), "guest").is_none());
    }
    assert!(authorization(&[0xff], "guest").is_none());
    assert!(authorization(PANEL.as_bytes(), "").is_none());
}

#[test]
fn a_failed_notice_can_arrive_with_http_success() {
    let response =
        |message| format!(r#"<title>SakuraFrp</title><div class="notice"> {message} </div>"#);
    assert!(rejected(response("密码错误").as_bytes()));
    assert!(!rejected(
        response("认证成功, 现在可以关闭页面并正常连接隧道了").as_bytes()
    ));
    assert!(!rejected(
        response("认证成功, 正在为您跳转到后续链接").as_bytes()
    ));
    assert!(!rejected(response("").as_bytes()));
    assert!(!rejected(PANEL.as_bytes()));
    assert!(!rejected(
        r#"<div class="notice">密码错误</div>"#.as_bytes()
    ));
}
