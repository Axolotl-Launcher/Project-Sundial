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

#[cfg(feature = "test-support")]
#[test]
fn search_field_switches_fill_only_while_focused() -> kit::Result<()> {
    use crate::{Focusable, InputState};
    struct Search(Entity<InputState>);
    impl Render for Search {
        fn render(&mut self, _: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
            v_flex()
                .p_5()
                .child(search_input(&self.0, false, false, cx).w(px(220.)))
        }
    }
    let app = kit::TestAppContext::single();
    let (handle, view) = crate::test_window!(&app, |cx| {
        Palette::Light.install(cx);
        kit::open_window(WindowOptions::default(), cx, |window, cx| {
            cx.new(|cx| Search(cx.new(|cx| InputState::new(window, cx))))
        })
    })?;
    let mut window = kit::VisualTestContext::from_window(handle, &app);
    let focus = window.update(|_, cx| view.read(cx).0.read(cx).focus_handle(cx));
    for (focused, color) in [(false, 0xF0F3F6), (true, 0xFFFFFF), (false, 0xF0F3F6)] {
        if focused {
            window.update(|w, cx| focus.focus(w, cx));
        } else {
            window.update(|w, cx| w.blur(cx));
        }
        window.update(|w, cx| {
            w.draw(cx).clear(cx);
            assert_search_fill(w, color, focused);
        });
    }
    app.quit();
    Ok(())
}

#[cfg(feature = "test-support")]
fn assert_search_fill(w: &Window, color: u32, focused: bool) {
    assert!(
        w.painted_quads().into_iter().any(|q| {
            q.bounds.size.width == px(220.).scale(w.scale_factor())
                && q.bounds.size.height == px(36.).scale(w.scale_factor())
                && q.background.as_solid() == Some(rgb(color).into())
                && q.corner_radii.top_left == px(18.).scale(w.scale_factor())
        }),
        "search fill when focused={focused}"
    );
}
