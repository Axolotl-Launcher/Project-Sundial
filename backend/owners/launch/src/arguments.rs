// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::collections::{BTreeMap, BTreeSet};

use crate::rules::{self, Target};
use crate::version::Argument;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Values {
    present: BTreeMap<String, String>,
    omitted: BTreeSet<String>,
}

impl Values {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.present.insert(key.into(), value.into());
        self
    }

    pub fn omit(&mut self, key: impl Into<String>) {
        self.omitted.insert(key.into());
    }

    pub fn get(&self, key: &str) -> Option<&str> {
        self.present.get(key).map(String::as_str)
    }

    pub fn is_omitted(&self, key: &str) -> bool {
        self.omitted.contains(key)
    }
}

pub fn substitute(argument: &str, values: &Values) -> String {
    let mut result = String::with_capacity(argument.len());
    let mut rest = argument;

    while let Some(start) = rest.find("${") {
        result.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        let Some(end) = after.find('}') else {
            result.push_str(&rest[start..]);
            return result;
        };
        let key = &after[..end];
        match values.get(key) {
            Some(value) => result.push_str(value),
            None => result.push_str(&rest[start..start + 2 + end + 1]),
        }
        rest = &after[end + 1..];
    }

    result.push_str(rest);
    result
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Value {
    Present(String),
    Absent,
}

pub trait Resolve {
    fn resolve(&self, name: &str) -> Value;
}

impl Resolve for Values {
    fn resolve(&self, name: &str) -> Value {
        match self.get(name) {
            Some(value) => Value::Present(value.to_string()),
            None => Value::Absent,
        }
    }
}

pub fn resolved(arguments: &[Argument], target: &Target, values: &impl Resolve) -> Vec<String> {
    let mut assembler = Assembler::default();
    for argument in rules::applicable(arguments, target) {
        assembler.push(&argument, values);
    }
    assembler.finish()
}

#[derive(Debug, Default)]
struct Assembler {
    kept: Vec<String>,
    pending_flag: Option<String>,
}

impl Assembler {
    fn push(&mut self, argument: &str, values: &impl Resolve) {
        match sole_placeholder(argument) {
            Some(name) => self.push_value(name, values),
            None => self.push_text(argument, values),
        }
    }

    fn push_value(&mut self, name: &str, values: &impl Resolve) {
        match values.resolve(name) {
            Value::Present(value) => {
                self.kept.extend(self.pending_flag.take());
                self.kept.push(value);
            }
            Value::Absent => self.pending_flag = None,
        }
    }

    fn push_text(&mut self, argument: &str, values: &impl Resolve) {
        self.close_pending();
        if is_flag(argument) {
            self.pending_flag = Some(argument.to_string());
        } else {
            self.kept.push(substitute_resolved(argument, values));
        }
    }

    fn close_pending(&mut self) {
        if let Some(flag) = self.pending_flag.take() {
            self.kept.push(flag);
        }
    }

    fn finish(mut self) -> Vec<String> {
        self.close_pending();
        self.kept
    }
}

fn is_flag(argument: &str) -> bool {
    argument.starts_with("--") && !argument.contains('=')
}

fn sole_placeholder(argument: &str) -> Option<&str> {
    argument
        .strip_prefix("${")
        .and_then(|rest| rest.strip_suffix('}'))
        .filter(|name| !name.contains('}') && !name.contains('{'))
}

fn substitute_resolved(argument: &str, values: &impl Resolve) -> String {
    let mut result = String::with_capacity(argument.len());
    let mut rest = argument;

    while let Some(start) = rest.find("${") {
        result.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        let Some(end) = after.find('}') else {
            result.push_str(&rest[start..]);
            return result;
        };
        match values.resolve(&after[..end]) {
            Value::Present(value) => result.push_str(&value),
            Value::Absent => {}
        }
        rest = &after[end + 1..];
    }

    result.push_str(rest);
    result
}

#[axlauncher_attributes::compat(
    reason = "Minecraft manifests before 1.13 (17w43a) state game arguments as a single whitespace-delimited minecraftArguments string",
    remove_when = "Minecraft versions prior to 1.13 (17w43a) are dropped"
)]
pub fn legacy_game(legacy: &str, modern: &[String], values: &Values) -> Vec<String> {
    let modern_options: std::collections::HashSet<&str> = modern
        .iter()
        .filter(|argument| argument.starts_with('-') && !argument.contains('='))
        .map(String::as_str)
        .collect();

    let mut tokens = legacy.split_whitespace().peekable();
    let mut assembler = Assembler::default();
    let values = LegacyValues(values);
    while let Some(token) = tokens.next() {
        if !modern_options.contains(token) {
            assembler.push(token, &values);
            continue;
        }
        skip_inline_value(&mut tokens);
    }
    assembler.finish()
}

#[axlauncher_attributes::compat(
    reason = "Placeholder resolver for pre-1.13 flat minecraftArguments strings",
    remove_when = "Minecraft versions prior to 1.13 (17w43a) are dropped"
)]
struct LegacyValues<'a>(&'a Values);

#[axlauncher_attributes::compat(
    reason = "Placeholder resolution for pre-1.13 flat minecraftArguments strings",
    remove_when = "Minecraft versions prior to 1.13 (17w43a) are dropped"
)]
impl Resolve for LegacyValues<'_> {
    fn resolve(&self, name: &str) -> Value {
        if self.0.is_omitted(name) {
            return Value::Absent;
        }
        match self.0.get(name) {
            Some(value) => Value::Present(value.to_owned()),
            None => Value::Present(format!("${{{name}}}")),
        }
    }
}

#[axlauncher_attributes::compat(
    reason = "Deduplicates inline option values when merging pre-1.13 flat minecraftArguments with modern arguments.game",
    remove_when = "Minecraft versions prior to 1.13 (17w43a) are dropped"
)]
fn skip_inline_value(tokens: &mut std::iter::Peekable<std::str::SplitWhitespace<'_>>) {
    let Some(next) = tokens.peek() else {
        return;
    };
    if !next.starts_with('-') {
        tokens.next();
    }
}

#[cfg(test)]
#[path = "../../../../tests/backend/owners/launch/src/arguments.rs"]
mod tests;
