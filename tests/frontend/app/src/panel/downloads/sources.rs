// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use axlauncher_core::desktop::settings::LauncherLanguage;
use axlauncher_ui::{
    AppContext, Context, ElementId, Palette, Render, Role, Window, WindowOptions,
    accessibility_snapshots, kit, px, size,
};
use gpui::{TestAppContext, VisualTestContext};
use std::time::Duration;

struct SourceList;

impl Render for SourceList {
    fn render(&mut self, _: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        section(
            &[
                SourceStatus {
                    name: SourceName::MinecraftLibraries,
                    state: SourceState::Degraded,
                    latency: Some(Duration::from_millis(120)),
                    bytes_per_second: Some(2 << 20),
                },
                SourceStatus {
                    name: SourceName::Mcim,
                    state: SourceState::Degraded,
                    latency: None,
                    bytes_per_second: None,
                },
            ],
            cx,
        )
    }
}

#[test]
fn recent_sources_expose_each_cell_and_align_columns_in_both_languages() -> gpui::Result<()> {
    let app = TestAppContext::single();
    let (handle, _) = axlauncher_ui::test_window!(&app, |cx| {
        kit::init(cx);
        Palette::Dark.install(cx);
        kit::open_window(WindowOptions::default(), cx, |_, cx| cx.new(|_| SourceList))
    })?;
    let mut window = VisualTestContext::from_window(handle, &app);
    for width in [440., 640., 1128.] {
        window.simulate_resize(size(px(width), px(400.)));
        for language in [
            LauncherLanguage::English,
            LauncherLanguage::SimplifiedChinese,
        ] {
            check_columns(&mut window, language, width);
        }
    }
    app.quit();
    Ok(())
}

fn check_columns(window: &mut VisualTestContext, language: LauncherLanguage, width: f32) {
    window.update(|window, cx| {
        crate::i18n::set_language(language, cx);
        window.refresh();
        window.draw(cx).clear(cx);
        let table = ElementId::from("download-sources");
        let nodes = accessibility_snapshots(window);
        let cells: Vec<_> = nodes
            .iter()
            .filter(|node| node.role() == Some(Role::Label) && node.path().contains(&table))
            .filter_map(|node| node.value())
            .collect();
        assert_eq!(cells.len(), 12, "header and two source rows: {cells:?}");
        let degraded = state(SourceState::Degraded, cx);
        assert_eq!(cells.iter().filter(|&&value| value == degraded).count(), 2);
        assert_eq!(
            state(SourceState::Open, cx),
            match language {
                LauncherLanguage::English => "Suspended",
                LauncherLanguage::SimplifiedChinese => "暂时停用",
                LauncherLanguage::TraditionalChinese => "暫時停用",
            }
        );
    });
    let latency = window.debug_bounds("source-latency").unwrap();
    let rate = window.debug_bounds("source-rate").unwrap();
    assert_eq!(
        latency.right(),
        window.debug_bounds("heading-latency").unwrap().right()
    );
    assert_eq!(
        rate.right(),
        window.debug_bounds("heading-rate").unwrap().right()
    );
    assert!(latency.right() < rate.left());
    assert!(rate.right() <= px(width));
    assert_eq!(latency.top(), rate.top());
}

#[test]
fn source_rates_keep_small_samples_distinct_from_zero() {
    assert_eq!(format_rate(0), "0 B/s");
    assert_eq!(format_rate(518), "518 B/s");
    assert_eq!(format_rate(32768), "32 KiB/s");
    assert_eq!(format_rate(2621440), "2.50 MiB/s");
}
