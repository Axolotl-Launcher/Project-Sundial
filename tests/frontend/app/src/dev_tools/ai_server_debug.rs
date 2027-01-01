// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_core::desktop::ai_server::{ModelFilter, ModelType, ProviderKeyInput};

use super::feedback::{key_input, parse_public_providers};
use super::search::{nonempty, search_filter};

#[test]
fn public_provider_parsing_splits_commas_and_whitespace() {
    assert_eq!(parse_public_providers(""), Vec::<String>::new());
    assert_eq!(parse_public_providers(" \t\n,, "), Vec::<String>::new());
    assert_eq!(parse_public_providers("alpha"), vec!["alpha"]);
    assert_eq!(
        parse_public_providers(" alpha,beta\n gamma\t"),
        vec!["alpha", "beta", "gamma"]
    );
}

#[test]
fn search_filter_parsing_omits_blank_inputs() {
    assert_eq!(search_filter("", "", ""), ModelFilter::default());
    assert_eq!(search_filter("  ", "\t", "\n"), ModelFilter::default());
    let filter = search_filter("  claude ", " anthropic\n", " chat ");
    assert_eq!(filter.query.as_deref(), Some("claude"));
    assert_eq!(filter.provider.as_deref(), Some("anthropic"));
    assert_eq!(filter.model_type, Some(ModelType::Chat));
    assert_eq!(nonempty(""), None);
    assert_eq!(nonempty("claude"), Some("claude".into()));
}

#[test]
fn entered_key_text_is_not_reinterpreted_as_null() {
    assert_eq!(key_input("null"), ProviderKeyInput::Text("null".into()));
    assert_eq!(
        key_input("  null  "),
        ProviderKeyInput::Text("  null  ".into())
    );
    assert_eq!(key_input(""), ProviderKeyInput::Text(String::new()));
}
