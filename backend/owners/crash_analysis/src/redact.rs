// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use regex::{Captures, Regex};
use serde::Serialize;
use std::{borrow::Cow, path::Path};

#[derive(Debug, Clone, Copy, Default, Serialize)]
pub struct RedactionCounts {
    pub tokens: u32,
    pub user_paths: u32,
    pub ips: u32,
    pub player: u32,
}

impl RedactionCounts {
    fn record_token(&mut self, value: &str) {
        if !value.eq_ignore_ascii_case("[redacted]") {
            self.tokens = self.tokens.saturating_add(1);
        }
    }

    // no-trace: sums local diagnostic counts without retaining log contents.
    pub fn accumulate(&mut self, other: Self) {
        self.tokens = self.tokens.saturating_add(other.tokens);
        self.user_paths = self.user_paths.saturating_add(other.user_paths);
        self.ips = self.ips.saturating_add(other.ips);
        self.player = self.player.saturating_add(other.player);
    }
}

const TOKEN_FIELD: &str = concat!(
    r"(?:(?:access|auth|refresh|session|id|identity|client|x)[_-]?token",
    r"|client[_-]?(?:secret|id)|(?:x[_-]?)?api[_-]?key",
    r"|password|passwd|(?:set[_-]?)?cookie|token)",
);
const AUTHORIZATION: &str = r"(?:proxy[_-]?)?authorization";
const QUOTED: &str = r#""(?:\\[^\r\n]|[^"\\\r\n])*"?|'(?:\\[^\r\n]|[^'\\\r\n])*'?"#;
const SCHEMES: &[&str] = &["Basic", "Bearer", "Token", "Bot", "Negotiate", "XBL3.0"];

pub struct Redactor {
    cookie_headers: Regex,
    authorization: Regex,
    tokens: Regex,
    credential: Regex,
    paths: Regex,
    ipv4: Regex,
    ipv6: Regex,
    identity: Option<Regex>,
    user: Option<Regex>,
    known_paths: Vec<(Regex, &'static str)>,
    secrets: Vec<String>,
}

impl Redactor {
    // no-trace: compiles fixed credential and identity matchers in memory.
    pub fn new() -> Result<Self, regex::Error> {
        Ok(Self {
            cookie_headers: Regex::new(
                r"(?i)(\b(?:set-cookie|cookie)[ \t]*:[ \t]*)(?P<value>[^\r\n]+)",
            )?,
            authorization: Regex::new(&format!(
                r#"(?i)(["']?{AUTHORIZATION}["']?\s*[:=]\s*)(?P<value>{QUOTED}|[^\r\n]+)"#
            ))?,
            tokens: Regex::new(&format!(
                concat!(
                    r#"(?i)((?:--(?:accessToken|uuid|xuid|clientId|password|token)(?:["']?[ \t]*,[ \t]*|[ \t]*=[ \t]*|\s+)"#,
                    r#"|["']?{field}["']?\s*[:=]\s*"#,
                    r#"|XBL3\.0[ \t]+|Session ID is token:))"#,
                    r#"(?P<value>(?:(?:{schemes})[ \t]+)?(?:{quoted}"#,
                    r#"|\[redacted\]|x=[^\s"',;\]]+;[^\s"',;\]]+|[^\s"',;\]]+))"#,
                ),
                field = TOKEN_FIELD,
                quoted = QUOTED,
                schemes = SCHEMES
                    .iter()
                    .map(|s| regex::escape(s))
                    .collect::<Vec<_>>()
                    .join("|"),
            ))?,
            credential: Regex::new(&format!("(?i)^(?:{TOKEN_FIELD}|{AUTHORIZATION})$"))?,
            paths: Regex::new(
                r"(?i)(?:[a-z]:[\\/]Users[\\/][^\\/\s]+|/home/[^/\s]+|/Users/[^/\s]+|USERNAME=[^\s]+|user\.home=[^\r\n]+)",
            )?,
            ipv4: Regex::new(r"(?:[0-9]{1,3}\.){3}[0-9]{1,3}")?,
            ipv6: Regex::new(r"(?i)(?:[0-9a-f]{0,4}:){2,}[0-9a-f:.]{0,39}(?:%[a-z0-9]+)?")?,
            identity: None,
            user: None,
            known_paths: Vec::new(),
            secrets: Vec::new(),
        })
    }

    pub fn with_identity(
        mut self,
        player: &str,
        uuid: &str,
        xuid: Option<&str>,
    ) -> Result<Self, regex::Error> {
        let mut patterns = Vec::new();
        if player.chars().count() >= 3 {
            Vec::push(&mut patterns, format!(r"\b{}\b", regex::escape(player)));
        }
        if !uuid.is_empty() {
            patterns.push(regex::escape(uuid));
        }
        patterns.extend(uuid_forms(uuid));
        if let Some(xuid) = xuid.filter(|value| !value.is_empty()) {
            patterns.push(regex::escape(xuid));
        }
        if !patterns.is_empty() {
            self.identity = Some(Regex::new(&format!("(?i)(?:{})", patterns.join("|")))?);
        }
        Ok(self)
    }

    pub fn with_user(mut self, user: Option<&str>) -> Result<Self, regex::Error> {
        self.user = user
            .filter(|user| user.chars().count() >= 3)
            .map(|user| Regex::new(&format!(r"(?i)\b{}\b", regex::escape(user))))
            .transpose()?;
        Ok(self)
    }

    pub fn with_paths<'a>(
        mut self,
        paths: impl IntoIterator<Item = (&'a Path, &'static str)>,
    ) -> Result<Self, regex::Error> {
        self.known_paths = paths
            .into_iter()
            .filter_map(|(path, placeholder)| {
                let pattern = path_pattern(&path.to_string_lossy());
                (!pattern.is_empty())
                    .then(|| Regex::new(&pattern).map(|pattern| (pattern, placeholder)))
            })
            .collect::<Result<_, _>>()?;
        Ok(self)
    }

    pub fn with_secrets(mut self, secrets: Vec<String>) -> Self {
        self.secrets = secrets
            .into_iter()
            .filter(|secret| !secret.is_empty())
            .collect();
        self.secrets
            .sort_by_key(|secret| std::cmp::Reverse(secret.len()));
        self
    }

    // no-trace: local sensitive text filtering with no I/O or trace context.
    pub fn is_credential_field(&self, key: &str) -> bool {
        self.credential.is_match(key)
    }

    // no-trace: local sensitive text filtering with no I/O or trace context.
    pub fn redact(&self, text: &str) -> (String, RedactionCounts) {
        let mut counts = RedactionCounts::default();
        let masked = mask_secrets(text, &self.secrets, &mut counts);
        let masked = self
            .cookie_headers
            .replace_all(&masked, |captures: &Captures<'_>| {
                let value = &captures["value"];
                counts.record_token(value);
                format!("{}[redacted]", &captures[1])
            });
        let masked = self
            .authorization
            .replace_all(&masked, |captures: &Captures<'_>| {
                mask_credential(captures, true, &mut counts)
            });
        let text = self.tokens.replace_all(&masked, |captures: &Captures<'_>| {
            mask_credential(captures, false, &mut counts)
        });
        let text = self.redact_paths(&text, &mut counts);
        (text, counts)
    }

    fn redact_paths(&self, text: &str, counts: &mut RedactionCounts) -> String {
        let mut ranges = self
            .known_paths
            .iter()
            .flat_map(|(path, replacement)| {
                path.find_iter(text)
                    .map(|matched| (matched.range(), *replacement))
            })
            .chain(
                self.paths
                    .find_iter(text)
                    .map(|matched| (matched.range(), "[user-path]")),
            )
            .collect::<Vec<_>>();
        if ranges.is_empty() {
            return self.redact_identifiers(text, counts).into_owned();
        }
        ranges.sort_by_key(|(range, _)| (range.start, std::cmp::Reverse(range.len())));
        let mut result = String::new();
        let mut previous = 0;
        let mut selected = ranges.into_iter();
        while let Some((range, placeholder)) = selected.find(|(range, _)| range.start >= previous) {
            result.push_str(&self.redact_identifiers(&text[previous..range.start], counts));
            result.push_str(placeholder);
            counts.user_paths = counts.user_paths.saturating_add(1);
            previous = range.end;
        }
        result.push_str(&self.redact_identifiers(&text[previous..], counts));
        result
    }

    fn redact_identifiers<'a>(&self, text: &'a str, counts: &mut RedactionCounts) -> Cow<'a, str> {
        let mut text = Cow::Borrowed(text);
        if let Some(user) = &self.user {
            replace(user, &mut text, "[user]", &mut counts.user_paths);
        }
        addresses(&self.ipv4, &mut text, &mut counts.ips);
        addresses(&self.ipv6, &mut text, &mut counts.ips);
        if let Some(identity) = &self.identity {
            replace(identity, &mut text, "[player]", &mut counts.player);
        }
        text
    }
}

fn path_pattern(text: &str) -> String {
    let text = text.trim_end_matches(['\\', '/']);
    if text.is_empty() {
        return String::new();
    }
    let separator = r"[\\/]+";
    let windows = text.as_bytes().get(1) == Some(&b':') || text.starts_with(r"\\");
    if !windows {
        return regex::escape(text);
    }
    let text = text.strip_prefix(r"\\?\").unwrap_or(text);
    let unc = text
        .strip_prefix(r"UNC\")
        .or_else(|| text.strip_prefix(r"\\"));
    let parts = unc
        .unwrap_or(text)
        .split(['\\', '/'])
        .map(regex::escape)
        .collect::<Vec<_>>();
    let prefix = if unc.is_some() {
        r"(?:\\\\\?\\UNC\\|[\\/]{2})"
    } else {
        r"(?:\\\\\?\\)?"
    };
    format!("(?i){prefix}{}", parts.join(separator))
}

fn uuid_forms(uuid: &str) -> Option<String> {
    let simple = uuid.replace('-', "");
    if simple.len() != 32 || !simple.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    Some(format!(
        "{}-?{}-?{}-?{}-?{}",
        &simple[..8],
        &simple[8..12],
        &simple[12..16],
        &simple[16..20],
        &simple[20..]
    ))
}

fn mask_credential(captures: &Captures<'_>, header: bool, counts: &mut RedactionCounts) -> String {
    let raw = &captures["value"];
    let (quote, value) = raw.split_at(usize::from(raw.starts_with(['"', '\''])));
    let value = value.strip_suffix(quote).unwrap_or(value);
    let (scheme, secret) = value
        .split_once([' ', '\t'])
        .filter(|(name, _)| {
            header
                && SCHEMES
                    .iter()
                    .any(|scheme| name.eq_ignore_ascii_case(scheme))
        })
        .map_or(("", value), |(name, rest)| {
            (&value[..name.len() + 1], rest.trim_start())
        });
    counts.record_token(secret);
    format!("{}{quote}{scheme}[redacted]{quote}", &captures[1])
}

fn mask_secrets<'a>(
    text: &'a str,
    secrets: &[String],
    counts: &mut RedactionCounts,
) -> Cow<'a, str> {
    let mut masked = Cow::Borrowed(text);
    for secret in secrets {
        let matches = masked.matches(secret).count();
        if matches > 0 {
            counts.tokens = counts
                .tokens
                .saturating_add(u32::try_from(matches).unwrap_or(u32::MAX));
            masked = Cow::Owned(masked.replace(secret, "[redacted]"));
        }
    }
    masked
}

fn replace(pattern: &Regex, text: &mut Cow<'_, str>, replacement: &str, count: &mut u32) {
    if let Cow::Owned(updated) = pattern.replace_all(text, |_: &Captures<'_>| {
        *count = count.saturating_add(1);
        replacement
    }) {
        *text = Cow::Owned(updated);
    }
}

fn addresses(pattern: &Regex, text: &mut Cow<'_, str>, count: &mut u32) {
    let mut result = String::new();
    let mut previous = 0;
    for matched in pattern.find_iter(text) {
        let prefix = &text[..matched.start()];
        let suffix = &text[matched.end()..];
        let address = matched
            .as_str()
            .split('%')
            .next()
            .and_then(|address| address.parse::<std::net::IpAddr>().ok());
        let exempt = address
            .is_none_or(|address| address.is_loopback() || address.is_unspecified())
            || prefix.ends_with('.')
            || suffix.starts_with('.')
            || prefix.split_whitespace().next_back().is_some_and(|word| {
                word.trim_matches([':', '='])
                    .eq_ignore_ascii_case("version")
            });
        if !exempt {
            result.push_str(&text[previous..matched.start()]);
            result.push_str("[ip]");
            *count = count.saturating_add(1);
            previous = matched.end();
        }
    }
    if previous > 0 {
        result.push_str(&text[previous..]);
        *text = Cow::Owned(result);
    }
}

#[cfg(test)]
#[path = "../../../../tests/backend/owners/crash_analysis/src/redact.rs"]
mod tests;
