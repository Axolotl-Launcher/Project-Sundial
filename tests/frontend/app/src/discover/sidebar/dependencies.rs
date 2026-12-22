// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use axlauncher_core::desktop::{
    content_catalog::{Provider, Relation, dependency_target},
    events::DesktopLifecycle,
};
use axlauncher_ui::{Palette, Role, WindowOptions, accessibility_snapshots, kit, size};
use gpui::{Modifiers, ScrollDelta, ScrollEvent, TestAppContext, VisualTestContext, point};
use std::{cell::RefCell, rc::Rc};

fn row(id: &str) -> RelatedProject {
    RelatedProject {
        name: format!("Project {id} with a very long name"),
        id: Some(id.into()),
        icon_url: None,
        relation: Relation {
            kind: RelationKind::Optional,
            project_id: Some(id.into()),
            version_id: None,
        },
    }
}

fn list(browse: Browse) -> Dependencies {
    Dependencies {
        browse,
        versions: ["1.5.6", "1.5.5"]
            .map(|number| Release {
                id: number.into(),
                number: number.into(),
                target: Some(dependency_target("1.21.5", Some("fabric"))),
                links: Vec::new(),
            })
            .into(),
        notice: None,
        selected: 0,
        rows: (0..16).map(|i| row(&i.to_string())).collect(),
        pending: None,
        failed: false,
        expanded: None,
    }
}

fn draw(test: &mut VisualTestContext) {
    test.run_until_parked();
    test.update(|w, cx| w.draw(cx).clear(cx));
}

fn click(test: &mut VisualTestContext, id: &'static str) {
    let bounds = test.debug_bounds(id).unwrap_or_else(|| panic!("{id}"));
    test.simulate_click(bounds.center(), Modifiers::default());
    draw(test);
}

fn select_previous_release(test: &mut VisualTestContext) {
    click(test, "dependency-release");
    draw(test);
    let option = test.update(|window, _| {
        accessibility_snapshots(window)
            .into_iter()
            .find(|node| {
                node.role() == Some(Role::MenuItem)
                    && node.label() == Some("1.5.5 · 1.21.5 · Fabric")
            })
            .expect("second release")
            .bounds()
    });
    test.simulate_click(option.center(), Modifiers::default());
    draw(test);
}

#[test]
fn narrow_list_opens_a_child_scrolls_and_resets_when_the_release_changes() -> gpui::Result<()> {
    let app = TestAppContext::single();
    let lifecycle = DesktopLifecycle::start()?;
    let opened = Rc::new(RefCell::new(None));
    let record = opened.clone();
    let (handle, view) = app.update(|cx| {
        Palette::Dark.install(cx);
        cx.set_reduce_motion(true);
        let browse = Browse {
            provider: Provider::Modrinth,
            images: crate::project_content::renderer().images(cx),
            runtime: lifecycle.events().runtime(),
            open: Rc::new(move |provider, id, _, _| {
                record.replace(Some((provider, id)));
            }),
        };
        kit::open_window(WindowOptions::default(), cx, |_, cx| {
            cx.new(|_| list(browse))
        })
    })?;
    let mut test = VisualTestContext::from_window(handle, &app);
    test.simulate_resize(size(px(300.), px(610.)));
    draw(&mut test);
    click(&mut test, "dependency-toggle:0");
    view.update(&mut test, |list, cx| {
        list.receive_children(Ok(Some(("2.0".into(), vec![row("child")]))));
        cx.notify();
    });
    draw(&mut test);
    click(&mut test, "related:child");
    assert_eq!(
        opened.borrow().as_ref(),
        Some(&(Provider::Modrinth, "child".to_owned()))
    );
    let row = test.debug_bounds("related:3").unwrap();
    let title = test.debug_bounds("dependency-release").unwrap();
    test.simulate_event(ScrollEvent {
        position: row.center(),
        delta: ScrollDelta::Pixels(point(px(0.), px(-140.))),
        ..Default::default()
    });
    draw(&mut test);
    assert!(test.debug_bounds("related:3").unwrap().top() < row.top());
    assert_eq!(test.debug_bounds("dependency-release").unwrap(), title);
    select_previous_release(&mut test);
    assert!(test.debug_bounds("related:child").is_none());
    view.read_with(&test, |list, _| {
        assert_eq!(list.selected, 1);
        assert!(list.expanded.is_none() && list.rows.is_empty())
    });
    app.quit();
    Ok(())
}
