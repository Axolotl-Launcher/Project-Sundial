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

pub(super) fn row(id: &str) -> RelatedProject {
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
        root: graph::Project {
            id: Some("root".into()),
            name: "Root project".into(),
            icon_url: None,
        },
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

fn graph_list(browse: Browse) -> Dependencies {
    let mut list = list(browse);
    list.rows.truncate(5);
    list.rows[0].name = "Fabric API".into();
    list.rows[0].relation.kind = RelationKind::Required;
    list.rows[1].name = "Mod Menu".into();
    list.rows[2].relation.kind = RelationKind::Embedded;
    list.rows[3].relation.kind = RelationKind::Incompatible;
    list.rows[4].name = "Config Library".into();
    list.versions[0].target = None;
    list.expanded = Some(Expansion {
        index: 1,
        result: Some(Ok(Some(("2.0".into(), vec![row("child")])))),
        _task: axlauncher_ui::Task::ready(()),
    });
    list
}

fn graph_window(
    app: &TestAppContext,
    open: super::super::Open,
    build: fn(Browse) -> Dependencies,
) -> gpui::Result<(VisualTestContext, DesktopLifecycle)> {
    let lifecycle = DesktopLifecycle::start()?;
    let __events_103 = lifecycle.events();
    let (handle, _) = axlauncher_ui::test_window!(&app, |cx| {
        Palette::Light.install(cx);
        cx.set_reduce_motion(true);
        let browse = Browse {
            provider: Provider::Modrinth,
            images: crate::project_content::renderer().images(cx),
            runtime: __events_103.runtime(),
            open,
        };
        kit::open_window(WindowOptions::default(), cx, move |_, cx| {
            cx.new(|_| build(browse))
        })
    })?;
    let mut test = VisualTestContext::from_window(handle, app);
    test.simulate_resize(size(px(1128.), px(780.)));
    draw(&mut test);
    click(&mut test, "dependency-browser");
    draw(&mut test);
    Ok((test, lifecycle))
}

fn show_indirect(test: &mut VisualTestContext) {
    let slider = test.debug_bounds("graph-depth").unwrap();
    test.simulate_click(
        point(slider.right() - px(3.), slider.center().y),
        Modifiers::default(),
    );
    draw(test);
}

#[test]
fn graph_fits_zoom_pans_and_restores_at_small_width() -> gpui::Result<()> {
    let app = TestAppContext::single();
    let (mut test, _lifecycle) =
        graph_window(&app, Rc::new(|_, _, _, _| unreachable!()), graph_list)?;
    for (width, height) in [(1128., 780.), (640., 480.), (1600., 1000.)] {
        test.simulate_resize(size(px(width), px(height)));
        draw(&mut test);
        let dialog = test.debug_bounds("dialog-0").unwrap();
        let area = test.debug_bounds("dependency-graph").unwrap();
        let first = test.debug_bounds("graph-node:1").unwrap();
        assert!(area.contains(&first.center()));
        assert!(area.size.height > px(height * 0.4), "{area:?}");
        click(&mut test, "graph-in");
        assert!(test.debug_bounds("graph-node:1").unwrap().center().x > first.center().x);
        click(&mut test, "graph-fit");
        assert_eq!(test.debug_bounds("graph-node:1").unwrap(), first);
        let origin = area.center() + point(px(40.), px(34.));
        let end = origin + point(px(26.), px(8.));
        test.simulate_mouse_down(origin, gpui::MouseButton::Left, Modifiers::default());
        test.simulate_mouse_move(end, gpui::MouseButton::Left, Modifiers::default());
        test.simulate_mouse_up(end, gpui::MouseButton::Left, Modifiers::default());
        draw(&mut test);
        assert!(test.debug_bounds("graph-node:1").unwrap().left() > first.left());
        test.simulate_keystrokes("0");
        draw(&mut test);
        assert_eq!(test.debug_bounds("graph-node:1").unwrap(), first);
        click(&mut test, "graph-size");
        let expanded = test.debug_bounds("dialog-0").unwrap();
        assert!(
            expanded.size.width > dialog.size.width && expanded.size.height > dialog.size.height,
            "{dialog:?} -> {expanded:?}"
        );
        assert!(test.debug_bounds("dependency-graph").unwrap().size.height > area.size.height);
        click(&mut test, "graph-size");
        assert_eq!(test.debug_bounds("dialog-0"), Some(dialog));
        assert_eq!(test.debug_bounds("dependency-graph"), Some(area));
    }
    test.simulate_keystrokes("escape");
    draw(&mut test);
    assert!(test.debug_bounds("dependency-graph").is_none());
    app.quit();
    Ok(())
}

#[test]
fn graph_filters_searches_and_opens_the_selected_child() -> gpui::Result<()> {
    let app = TestAppContext::single();
    let opened = Rc::new(RefCell::new(None));
    let record = opened.clone();
    let (mut test, _lifecycle) = graph_window(
        &app,
        Rc::new(move |source, id, _, _| {
            record.replace(Some((source, id)));
        }),
        graph_list,
    )?;
    assert!(test.debug_bounds("graph-node:6").is_none());
    click(&mut test, "graph-filter:discover.related.optional");
    assert!(test.debug_bounds("graph-node:2").is_none());
    assert!(test.debug_bounds("graph-node:1").is_some());
    click(&mut test, "graph-filter:discover.related.optional");
    show_indirect(&mut test);
    assert!(test.debug_bounds("graph-node:6").is_some());
    click(&mut test, "graph-search");
    test.simulate_input("child");
    draw(&mut test);
    assert!(test.debug_bounds("graph-node:1").is_none());
    assert!(test.debug_bounds("graph-node:2").is_some());
    click(&mut test, "graph-node:6");
    assert_eq!(
        opened.borrow().as_ref(),
        Some(&(Provider::Modrinth, "child".to_owned()))
    );
    assert!(test.debug_bounds("dependency-graph").is_none());
    app.quit();
    Ok(())
}

#[test]
fn a_capped_graph_still_resolves_and_retries_visible_branches() -> gpui::Result<()> {
    let app = TestAppContext::single();
    let (mut test, _lifecycle) =
        graph_window(&app, Rc::new(|_, _, _, _| unreachable!()), |browse| {
            let mut list = list(browse);
            list.versions[0].target = None;
            list.rows = (0..150).map(|i| row(&i.to_string())).collect();
            // The only eligible lookup fails local version validation before any network access.
            list.rows[0].relation.version_id = Some("invalid pin".into());
            list
        })?;
    assert!(test.debug_bounds("graph-limit").is_some());
    assert!(test.debug_bounds("retry-graph").is_none());
    show_indirect(&mut test);
    assert!(test.debug_bounds("retry-graph").is_some());
    test.simulate_resize(size(px(640.), px(480.)));
    draw(&mut test);
    click(&mut test, "retry-graph");
    assert!(test.debug_bounds("graph-limit").is_some());
    assert!(test.debug_bounds("retry-graph").is_some());
    click(&mut test, "graph-filter:discover.related.optional");
    assert!(test.debug_bounds("retry-graph").is_none());
    assert!(test.debug_bounds("graph-limit").is_some());
    app.quit();
    Ok(())
}

#[test]
fn narrow_list_opens_a_child_scrolls_and_resets_when_the_release_changes() -> gpui::Result<()> {
    let app = TestAppContext::single();
    let lifecycle = DesktopLifecycle::start()?;
    let opened = Rc::new(RefCell::new(None));
    let record = opened.clone();
    let __events_246 = lifecycle.events();
    let (handle, view) = axlauncher_ui::test_window!(&app, |cx| {
        Palette::Dark.install(cx);
        cx.set_reduce_motion(true);
        let browse = Browse {
            provider: Provider::Modrinth,
            images: crate::project_content::renderer().images(cx),
            runtime: __events_246.runtime(),
            open: Rc::new(move |provider, id, _, _| {
                record.replace(Some((provider, id)));
            }),
        };
        kit::open_window(WindowOptions::default(), cx, move |_, cx| {
            cx.new(|_| list(browse))
        })
    })?;
    let mut test = VisualTestContext::from_window(handle, &app);
    test.simulate_resize(size(px(300.), px(610.)));
    check_first_page(&mut test, &view);
    click(&mut test, "dependency-toggle:0");
    assert!(test.debug_bounds("children-loading").is_some());
    view.update(&mut test, |list, cx| {
        list.receive_children(Ok(Some(("2.0".into(), vec![row("child")]))));
        cx.notify();
    });
    draw(&mut test);
    assert!(test.debug_bounds("children-loading").is_none());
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

fn check_first_page(test: &mut VisualTestContext, view: &gpui::Entity<Dependencies>) {
    let rows = view.update(test, |list, cx| {
        list.pending = Some(Task::ready(()));
        cx.notify();
        std::mem::take(&mut list.rows)
    });
    draw(test);
    assert!(test.debug_bounds("dependencies-loading").is_some());
    view.update(test, |list, cx| {
        list.receive(Ok(rows));
        cx.notify();
    });
    draw(test);
    assert!(test.debug_bounds("dependencies-loading").is_none());
}

#[test]
fn graph_zoom_keeps_the_pointer_anchor_and_depth_zero_hides_all_dependencies() -> gpui::Result<()> {
    let app = TestAppContext::single();
    let (mut test, _lifecycle) =
        graph_window(&app, Rc::new(|_, _, _, _| unreachable!()), graph_list)?;
    let first = test.debug_bounds("graph-node:1").unwrap();
    let other = test.debug_bounds("graph-node:2").unwrap();
    test.simulate_event(ScrollEvent {
        position: first.center(),
        delta: ScrollDelta::Pixels(point(px(0.), px(48.))),
        ..Default::default()
    });
    draw(&mut test);
    let after = test.debug_bounds("graph-node:1").unwrap();
    assert!((after.center() - first.center()).magnitude() <= 2.);
    assert!(after.size.width > first.size.width);
    assert_ne!(test.debug_bounds("graph-node:2").unwrap(), other);
    let slider = test.debug_bounds("graph-depth").unwrap();
    test.simulate_click(
        point(slider.left() + px(3.), slider.center().y),
        Modifiers::default(),
    );
    draw(&mut test);
    assert!(test.debug_bounds("graph-node:1").is_none());
    assert!(test.debug_bounds("graph-node:2").is_none());
    click(&mut test, "graph-depth");
    assert!(test.debug_bounds("graph-node:1").is_some());
    app.quit();
    Ok(())
}
