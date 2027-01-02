// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_ui::{
    Context, IntoElement, Palette, Render, Role, WindowExt, WindowOptions, accessibility_snapshots,
    kit, size,
};
use gpui::{TestAppContext, VisualTestContext};

use super::*;

struct Findings;

impl Render for Findings {
    fn render(&mut self, _: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let primary = finding_section(
            "out-of-memory",
            "crash.rule.out-of-memory.title",
            "crash.rule.out-of-memory.body",
            &["raise-memory".into(), "review-memory".into()],
            ["First memory evidence", "Second memory evidence"]
                .map(str::to_owned)
                .into_iter()
                .enumerate()
                .map(|(i, text)| evidence_line(i, text, None, cx)),
            true,
            cx,
        );
        let secondary = finding_section(
            "java-version",
            "crash.rule.java-version.title",
            "crash.rule.java-version.body",
            &["change-java".into()],
            [evidence_line(
                0,
                "Java version evidence".to_owned(),
                None,
                cx,
            )]
            .into_iter(),
            false,
            cx,
        );
        finding_list(Some(primary), [secondary].into_iter(), cx)
    }
}

#[test]
fn repeated_crash_findings_keep_each_accessible_label() -> gpui::Result<()> {
    let app = TestAppContext::single();
    let (handle, _) = axlauncher_ui::test_window!(&app, |cx| {
        kit::init(cx);
        kit::open_window(WindowOptions::default(), cx, |_, cx| cx.new(|_| Findings))
    })?;
    let mut window = VisualTestContext::from_window(handle, &app);
    window.update(|window, cx| {
        window.draw(cx).clear(cx);
        let nodes = accessibility_snapshots(window);
        let labels = nodes.iter().filter(|node| node.role() == Some(Role::Label));
        assert_eq!(labels.clone().count(), 10);
        let primary = tr(cx, "crash.rule.out-of-memory.title");
        let secondary = tr(cx, "crash.rule.java-version.title");
        let possible = format!("Possible cause · {secondary}");
        let first = labels
            .clone()
            .find(|node| node.value() == Some(primary))
            .unwrap();
        let second = labels
            .clone()
            .find(|node| node.value() == Some(&possible))
            .unwrap();
        assert!(first.bounds().bottom() <= second.bounds().top());
        assert!(!labels.clone().any(|node| node.value() == Some(secondary)));
        for evidence in [
            "First memory evidence",
            "Second memory evidence",
            "Java version evidence",
        ] {
            assert!(
                labels.clone().any(|node| node.value() == Some(evidence)),
                "missing {evidence}"
            );
        }
    });
    app.quit();
    Ok(())
}

#[test]
fn possible_cause_opens_its_log_line_without_dismissing_the_guide() -> gpui::Result<()> {
    use axlauncher_core::desktop::settings::LauncherLanguage;

    let app = TestAppContext::single();
    let (handle, reader) = axlauncher_ui::test_window!(&app, |cx| {
        Palette::Dark.install(cx);
        cx.set_reduce_motion(true);
        kit::open_window(WindowOptions::default(), cx, |window, cx| {
            cx.new(|cx| Reader::preview("console.log", "start\nerror".into(), window, cx))
        })
    })?;
    let mut visual = VisualTestContext::from_window(handle, &app);
    for (width, language, title, with_primary) in [
        (
            640.,
            LauncherLanguage::SimplifiedChinese,
            "可能原因 · 模组不兼容",
            false,
        ),
        (
            1128.,
            LauncherLanguage::English,
            "Possible cause · Mods are incompatible",
            true,
        ),
    ] {
        visual.simulate_resize(size(px(width), px(720.)));
        visual.update(|_, cx| crate::i18n::set_language(language, cx));
        open_possible_cause(&mut visual, reader.clone(), with_primary);
        visual.run_until_parked();
        let point = evidence_button(&mut visual, &reader, title);
        visual.simulate_click(point, gpui::Modifiers::default());
        visual.run_until_parked();
        visual.update(|window, cx| {
            assert!(window.has_active_dialog(cx));
            assert_eq!(reader.read(cx).guide_tab.get(), 0);
            window.close_dialog(cx);
        });
    }
    app.quit();
    Ok(())
}

fn open_possible_cause(visual: &mut VisualTestContext, source: Entity<Reader>, with_primary: bool) {
    visual.update(|window, cx| {
        open_quiet_dialog(window, cx, move |dialog, _, cx| {
            let primary = with_primary.then_some(finding_section(
                "java-version",
                "crash.rule.java-version.title",
                "crash.rule.java-version.body",
                &[],
                [evidence_line(0, "start".into(), None, cx)].into_iter(),
                true,
                cx,
            ));
            let jump = Jump {
                location: LogLocation {
                    name: "console.log",
                    line: 2,
                },
                reader: source.clone(),
            };
            let cause = finding_section(
                "incompatible-mods",
                "crash.rule.incompatible-mods.title",
                "crash.rule.incompatible-mods.body",
                &["review-mods".into()],
                [evidence_line(0, "error".into(), Some(jump), cx)].into_iter(),
                false,
                cx,
            );
            dialog.child(finding_list(primary, [cause].into_iter(), cx))
        });
    });
}

fn evidence_button(
    visual: &mut VisualTestContext,
    reader: &Entity<Reader>,
    title: &str,
) -> gpui::Point<gpui::Pixels> {
    visual.update(|window, cx| {
        window.draw(cx).clear(cx);
        let nodes = accessibility_snapshots(window);
        assert!(
            nodes
                .iter()
                .any(|node| node.visible() && node.value() == Some(title))
        );
        assert!(
            !nodes
                .iter()
                .any(|node| node.value() == Some(tr(cx, "crash.unrecognized")))
        );
        reader.read(cx).guide_tab.set(1);
        nodes
            .iter()
            .find(|node| {
                node.visible()
                    && node
                        .label()
                        .is_some_and(|label| label.contains("console.log:2"))
            })
            .unwrap()
            .bounds()
            .center()
    })
}
