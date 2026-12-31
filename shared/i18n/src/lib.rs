// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::collections::BTreeMap;
use std::sync::LazyLock;

use rust_embed::RustEmbed;

pub const SOURCE_LOCALE: &str = "en-US";

#[derive(RustEmbed)]
#[folder = "locales/"]
struct LocaleFiles;

type Catalog = BTreeMap<String, String>;
static CATALOGS: LazyLock<BTreeMap<String, Catalog>> = LazyLock::new(load_catalogs);

fn load_catalogs() -> BTreeMap<String, Catalog> {
    LocaleFiles::iter()
        .filter_map(|file| {
            let locale = file.strip_suffix(".json")?;
            let asset = LocaleFiles::get(&file).expect("listed locale file is embedded");
            let catalog = serde_json::from_slice(&asset.data)
                .unwrap_or_else(|error| panic!("invalid translation catalog {file}: {error}"));
            Some((locale.to_owned(), catalog))
        })
        .collect()
}

pub fn text(locale: &str, key: &'static str) -> &'static str {
    CATALOGS
        .get(locale)
        .and_then(|catalog| catalog.get(key))
        .filter(|message| !message.is_empty())
        .or_else(|| CATALOGS[SOURCE_LOCALE].get(key))
        .map_or(key, String::as_str)
}

pub fn interpolate(template: &str, arguments: &[(&str, &str)]) -> String {
    let mut result = String::with_capacity(template.len());
    let mut tail = template;
    while let Some((literal, rest)) = tail.split_once('{') {
        let Some((name, remainder)) = rest.split_once('}') else {
            break;
        };
        result.push_str(literal);
        if let Some((_, value)) = arguments.iter().find(|(argument, _)| *argument == name) {
            result.push_str(value);
        } else {
            result.push('{');
            result.push_str(name);
            result.push('}');
        }
        tail = remainder;
    }
    result.push_str(tail);
    result
}

#[cfg(test)]
mod tests;
