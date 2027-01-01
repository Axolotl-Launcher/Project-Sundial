// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::{
    AppContext, Context, IndexPath, IntoElement, Palette, ParentElement, QuietSwitch, Render,
    SearchableVec, Select, SelectState, Window, WindowOptions, accessibility_snapshots, kit,
    v_flex,
};

struct Fixture(Entity<SelectState<SearchableVec<&'static str>>>);

impl Render for Fixture {
    fn render(&mut self, _: &mut Window, _: &mut Context<'_, Self>) -> impl IntoElement {
        v_flex()
            .child(
                Select::new(&self.0)
                    .accessibility_id("prefs.mode")
                    .accessibility_label("Mode"),
            )
            .child(QuietSwitch::new("switch", "Enabled", true).accessibility_id("prefs.enabled"))
    }
}

#[test]
fn wrappers_forward_accessibility_ids_to_kit_controls() -> kit::Result<()> {
    let app = kit::TestAppContext::single();
    let (handle, _) = crate::test_window!(&app, |cx| {
        Palette::Dark.install(cx);
        kit::open_window(WindowOptions::default(), cx, |window, cx| {
            cx.new(|cx| {
                let picker = cx.new(|cx| {
                    SelectState::new(
                        SearchableVec::new(vec!["One", "Two"]),
                        Some(IndexPath::new(0)),
                        window,
                        cx,
                    )
                });
                Fixture(picker)
            })
        })
    })?;
    let mut window = kit::VisualTestContext::from_window(handle, &app);
    window.update(|window, cx| {
        window.draw(cx).clear(cx);
        let nodes = accessibility_snapshots(window);
        let select = nodes
            .iter()
            .find(|node| node.author_id() == Some("prefs.mode"))
            .expect("select author id");
        assert_eq!(select.label(), Some("Mode"));
        let switch = nodes
            .iter()
            .find(|node| node.author_id() == Some("prefs.enabled"))
            .expect("switch author id");
        assert_eq!(switch.label(), Some("Enabled"));
    });
    app.quit();
    Ok(())
}
