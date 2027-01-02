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
