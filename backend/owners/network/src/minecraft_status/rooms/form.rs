// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use html5ever::{
    TokenizerResult,
    tokenizer::{
        BufferQueue, CharacterTokens, EndTag, NullCharacterToken, ParseError, StartTag, Tag,
        TagToken, Token, TokenSink, TokenSinkResult, Tokenizer, TokenizerOpts, states::RawKind,
    },
};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
};

// https://github.com/natfrp/auth-guest/blob/master/authpass.go
pub(super) fn authorization(page: &[u8], password: &str) -> Option<String> {
    let tokens = Panel::parse(page)?;
    let mut fields = HashMap::new();
    let mut form = None;
    for token in &tokens {
        let TagToken(tag) = token else { continue };
        match (tag.kind, tag.name.as_ref()) {
            (StartTag, "form") if form.is_none() && local_post(tag) => {
                form = Some(StartTag);
                continue;
            }
            (EndTag, "form") if form == Some(StartTag) => {
                form = Some(EndTag);
                continue;
            }
            (_, "form") => return None,
            (StartTag, "input") => (),
            _ => continue,
        }
        let Some(name) = attr(tag, "name") else {
            continue;
        };
        if form != Some(StartTag)
            || attr(tag, "form").is_some()
            || fields.insert(name, tag).is_some()
        {
            return None;
        }
    }
    if form != Some(EndTag) || password.is_empty() || !fields.contains_key("pw") {
        return None;
    }
    // frpc binds both opaque values to the visitor. An unchecked persist_auth is omitted.
    Some(
        url::form_urlencoded::Serializer::new(String::new())
            .append_pair("csrf", value(fields.get("csrf")?)?)
            .append_pair("ip", value(fields.get("ip")?)?)
            .append_pair("pw", password)
            .finish(),
    )
}

fn local_post(tag: &Tag) -> bool {
    attr(tag, "method").is_none_or(|m| m.eq_ignore_ascii_case("post"))
        && matches!(attr(tag, "action"), None | Some("" | "/" | "./"))
}

fn value(tag: &Tag) -> Option<&str> {
    let value = attr(tag, "value")?;
    (value.len() <= 1024 && !value.trim().is_empty() && !value.chars().any(char::is_control))
        .then_some(value)
}

fn attr<'a>(tag: &'a Tag, name: &str) -> Option<&'a str> {
    tag.attrs
        .iter()
        .find(|attr| &*attr.name.local == name)
        .map(|attr| attr.value.as_ref())
}

pub(super) fn rejected(page: &[u8]) -> bool {
    let Some(tokens) = Panel::parse(page) else {
        return false;
    };
    let mut notice = String::new();
    let mut inside = false;
    for token in tokens {
        match token {
            TagToken(tag) if &*tag.name == "div" && inside && tag.kind == EndTag => {
                let text = notice.trim();
                return !text.is_empty() && !text.starts_with("认证成功");
            }
            TagToken(tag) if &*tag.name == "div" && attr(&tag, "class") == Some("notice") => {
                inside = true;
            }
            CharacterTokens(text) if inside => notice.push_str(&text),
            _ => (),
        }
    }
    false
}

impl Panel {
    fn parse(page: &[u8]) -> Option<Vec<Token>> {
        let input = BufferQueue::default();
        input.push_back(str::from_utf8(page).ok()?.into());
        let parser = Tokenizer::new(Panel::default(), TokenizerOpts::default());
        if parser.feed(&input) != TokenizerResult::Done {
            return None;
        }
        parser.end();
        let tokens = parser.sink.tokens.into_inner();
        if tokens
            .iter()
            .any(|t| matches!(t, ParseError(_) | NullCharacterToken))
        {
            return None;
        }
        let branded = tokens.iter().any(|t| {
        matches!(t, CharacterTokens(text) if text.contains("SakuraFrp") || text.contains("Sakura Frp"))
    });
        branded.then_some(tokens)
    }
}

#[derive(Default)]
struct Panel {
    tokens: RefCell<Vec<Token>>,
    skip_text: Cell<bool>,
}

impl TokenSink for Panel {
    type Handle = ();

    fn process_token(&self, token: Token, _: u64) -> TokenSinkResult<()> {
        if matches!(token, CharacterTokens(_)) && self.skip_text.get() {
            return TokenSinkResult::Continue;
        }
        if let TagToken(tag) = &token
            && tag.kind == StartTag
            && let Some(kind) = raw_text(tag.name.as_ref())
        {
            self.skip_text.set(&*tag.name != "title");
            return TokenSinkResult::RawData(kind);
        }
        self.skip_text.set(false);
        self.tokens.borrow_mut().push(token);
        TokenSinkResult::Continue
    }
}

fn raw_text(tag: &str) -> Option<RawKind> {
    match tag {
        "script" => Some(RawKind::ScriptData),
        "title" | "textarea" => Some(RawKind::Rcdata),
        "style" | "template" | "noscript" | "iframe" | "xmp" => Some(RawKind::Rawtext),
        _ => None,
    }
}

#[cfg(test)]
#[path = "../../../../../../tests/backend/owners/network/src/minecraft_status/rooms/form.rs"]
mod tests;
