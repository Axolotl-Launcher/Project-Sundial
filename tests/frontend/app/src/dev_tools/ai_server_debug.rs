// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_core::desktop::ai_client::{AiClientError, ChatProtocol, StreamEvent};
use axlauncher_core::desktop::ai_server::{ModelFilter, ModelType, ProviderKeyInput};

use super::client::{
    MAX_STREAM_RESULT_BYTES, StreamAccumulator, client_config, parse_protocol, protocol_error_text,
};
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
fn catalog_rows_and_simultaneous_feedback_have_distinct_accessibility_nodes() -> gpui::Result<()> {
    use super::{AiServerDebug, ModelRecord, feedback::Feedback};
    use axlauncher_core::desktop::{events::DesktopLifecycle, settings::SettingsSnapshot};
    use axlauncher_ui::{AppContext, Palette, WindowOptions, accessibility_snapshots, kit};
    use gpui::{TestAppContext, VisualTestContext};

    let lifecycle = DesktopLifecycle::start()?;
    let events = lifecycle.events();
    let app = TestAppContext::single();
    let (handle, view) = axlauncher_ui::test_window!(&app, |cx| {
        Palette::Dark.install(cx);
        kit::open_window(WindowOptions::default(), cx, |window, cx| {
            cx.new(|cx| {
                AiServerDebug::new(
                    None,
                    SettingsSnapshot::download_options(None),
                    events,
                    window,
                    cx,
                )
            })
        })
    })?;
    let mut visual = VisualTestContext::from_window(handle, &app);
    visual.simulate_accessibility_activation();
    view.update(&mut visual, |panel, cx| {
        for id in ["first", "second"] {
            let provider = serde_json::json!({"id": id, "name": id});
            let model =
                serde_json::json!({"id": "shared-model", "name": "shared-model", "type": "chat"});
            panel
                .providers
                .push(serde_json::from_value(provider).unwrap());
            panel.models.push(ModelRecord {
                provider_id: id.into(),
                provider_name: id.into(),
                model: serde_json::from_value(model).unwrap(),
            });
        }
        panel.feedback = Some(Feedback::success("Catalog ready".into()));
        panel.selection_feedback = Some(Feedback::error("Selection failed".into()));
        cx.notify();
    });
    visual.update(|window, cx| {
        window.draw(cx).clear(cx);
        assert!(window.is_a11y_active());
        let nodes = accessibility_snapshots(window);
        for text in ["Catalog ready", "Selection failed"] {
            assert!(nodes.iter().any(|node| node.value() == Some(text)));
        }
        let values = nodes.iter().filter_map(|node| node.value());
        for id in ["first", "second"] {
            assert_eq!(
                values.clone().filter(|value| value.starts_with(id)).count(),
                2
            );
        }
    });
    app.quit();
    Ok(())
}

#[test]
fn client_output_preview_truncates_on_character_boundaries() {
    let short = super::client_view::preview("short");
    assert_eq!(short, "short");
    let long = "é".repeat(5000);
    let shown = super::client_view::preview(&long);
    assert_eq!(shown.chars().count(), 4001);
    assert!(shown.ends_with('…'));
    assert!(shown.chars().take(4000).all(|character| character == 'é'));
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

#[test]
fn debug_protocol_parsing_accepts_auto_and_supported_protocols() {
    assert_eq!(parse_protocol(""), Ok(None));
    assert_eq!(parse_protocol("  auto  "), Ok(None));
    assert_eq!(parse_protocol(" AUTO "), Ok(None));
    assert_eq!(
        parse_protocol("chat-completions"),
        Ok(Some(ChatProtocol::ChatCompletions))
    );
    assert_eq!(
        parse_protocol("responses"),
        Ok(Some(ChatProtocol::Responses))
    );
    assert_eq!(
        parse_protocol(" messages "),
        Ok(Some(ChatProtocol::Messages))
    );
}

#[test]
fn debug_protocol_parsing_rejects_unknown_names_with_localized_error() {
    assert_eq!(parse_protocol("bogus"), Err("bogus"));
    assert_eq!(
        protocol_error_text("Unknown protocol '{protocol}'.", "bogus"),
        "Unknown protocol 'bogus'."
    );
}

#[test]
fn debug_client_config_adds_anonymous_custom_provider_only_with_base_url() {
    let catalog = client_config("demo", "demo-model", "", vec!["public".into()]);
    assert_eq!(catalog.public_providers, vec!["public"]);
    assert!(catalog.custom_providers.is_empty());
    let custom = client_config("demo", "demo-model", "http://127.0.0.1:8080/v1", Vec::new());
    assert_eq!(custom.custom_providers.len(), 1);
    let provider = &custom.custom_providers[0];
    assert_eq!(provider.id, "demo");
    assert_eq!(provider.name, "demo");
    assert!(provider.anonymous);
    assert_eq!(
        provider.base_url.as_deref(),
        Some("http://127.0.0.1:8080/v1")
    );
    assert_eq!(provider.models.len(), 1);
    assert_eq!(provider.models[0].id, "demo-model");
    assert_eq!(
        provider.models[0].base_url.as_deref(),
        Some("http://127.0.0.1:8080/v1")
    );
}

#[test]
fn debug_stream_accumulator_rejects_many_small_deltas_past_budget() {
    let mut accumulator = StreamAccumulator::default();
    let chunk = "x".repeat(1024);
    let iterations = MAX_STREAM_RESULT_BYTES / chunk.len() + 1;
    let mut failure = None;
    for _ in 0..iterations {
        if let Err(error) = accumulator.apply(StreamEvent::TextDelta(chunk.clone())) {
            failure = Some(error);
            break;
        }
    }
    assert!(matches!(
        failure,
        Some(AiClientError::ResponseTooLarge { limit }) if limit == MAX_STREAM_RESULT_BYTES
    ));
    assert!(accumulator.retained_bytes() <= MAX_STREAM_RESULT_BYTES);
}

#[test]
fn debug_stream_accumulator_counts_tool_arguments() {
    let mut accumulator = StreamAccumulator::default();
    accumulator
        .apply(StreamEvent::ToolCallStart {
            id: "call_1".into(),
            name: "lookup".into(),
        })
        .unwrap();
    let error = accumulator
        .apply(StreamEvent::ToolCallDelta {
            id: "call_1".into(),
            arguments: "x".repeat(MAX_STREAM_RESULT_BYTES),
        })
        .unwrap_err();
    assert!(matches!(error, AiClientError::ResponseTooLarge { .. }));
}
