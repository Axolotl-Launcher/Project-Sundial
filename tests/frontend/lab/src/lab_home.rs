use axlauncher_ui::{
    ElementId, MouseButton, MouseDownEvent, MouseUpEvent, Palette, WindowOptions,
    accessibility_snapshots, kit, set_interface_locale,
};
use gpui::{TestAppContext, VisualTestContext};

use super::*;

#[test]
fn lab_uses_the_shell_locale_and_returns_to_the_tool_picker() -> gpui::Result<()> {
    let app = TestAppContext::single();
    let (handle, home) = axlauncher_ui::test_window!(&app, |cx| {
        kit::init(cx);
        Palette::Dark.install(cx);
        set_interface_locale("en-US", cx);
        kit::open_window(WindowOptions::default(), cx, |window, cx| {
            cx.new(|cx| LabHome::new(window, cx))
        })
    })?;
    let mut window = VisualTestContext::from_window(handle, &app);
    window.update(|window, cx| {
        assert_eq!(tr(cx, Tool::SeedMap.title_key()), "Seed map");
        let (category, favorite_filter) = {
            let lab = home.read(cx);
            (lab.category.clone(), lab.favorite_filter.clone())
        };
        category.update(cx, |picker, cx| {
            picker.set_selected_value(&Some(Category::World), window, cx);
        });
        favorite_filter.update(cx, |picker, cx| {
            picker.set_selected_value(&FavoriteFilter::NotFavorite, window, cx);
        });
        set_interface_locale("zh-CN", cx);
        home.update(cx, |lab, cx| lab.refresh_language(window, cx));
        assert_eq!(tr(cx, Tool::SeedMap.title_key()), "种子地图");
        assert_eq!(
            category.read(cx).selected_value(),
            Some(&Some(Category::World))
        );
        assert_eq!(
            favorite_filter.read(cx).selected_value(),
            Some(&FavoriteFilter::NotFavorite)
        );
    });
    assert_picker_title(&mut window, "lab-category", "世界");
    assert_picker_title(&mut window, "lab-favorites", "未收藏");
    click(&mut window, ("lab-enter", Tool::SeedMap as usize));
    app.read(|cx| assert_eq!(home.read(cx).tool, Some(Tool::SeedMap)));
    window.update(|window, cx| window.draw(cx).clear(cx));
    app.executor()
        .advance_clock(std::time::Duration::from_millis(105));
    window.update(|window, cx| window.draw(cx).clear(cx));
    return_from_tool(&mut window, &home);
    app.read(|cx| assert_eq!(home.read(cx).tool, None));
    app.update(|cx| set_interface_locale("en-US", cx));
    app.quit();
    Ok(())
}

#[test]
fn workshop_is_a_creation_tool_with_a_localized_breadcrumb() -> gpui::Result<()> {
    let app = TestAppContext::single();
    let (handle, home) = axlauncher_ui::test_window!(&app, |cx| {
        kit::init(cx);
        Palette::Dark.install(cx);
        set_interface_locale("zh-CN", cx);
        cx.set_reduce_motion(true);
        kit::open_window(WindowOptions::default(), cx, |window, cx| {
            cx.new(|cx| LabHome::new(window, cx))
        })
    })?;
    let mut window = VisualTestContext::from_window(handle, &app);
    window.update(|window, cx| {
        home.read(cx).category.clone().update(cx, |picker, cx| {
            picker.set_selected_value(&Some(Category::Creation), window, cx)
        });
        assert_eq!(
            home.read(cx).visible(cx),
            vec![Tool::Workshop, Tool::BannerDesigner, Tool::RecipeGenerator]
        );
    });
    click(&mut window, ("lab-enter", Tool::Workshop as usize));
    app.read(|cx| assert_eq!(home.read(cx).tool_title(cx), Some("投影工坊")));
    return_from_tool(&mut window, &home);
    app.read(|cx| assert_eq!(home.read(cx).tool, None));
    app.quit();
    Ok(())
}

fn return_from_tool(window: &mut VisualTestContext, home: &gpui::Entity<LabHome>) {
    window.run_until_parked();
    window.update(|window, cx| {
        window.draw(cx).clear(cx);
        let back = ElementId::from("lab-back");
        assert!(
            accessibility_snapshots(window)
                .iter()
                .all(|node| node.path().last() != Some(&back))
        );
        home.update(cx, LabHome::back);
    });
}

fn click(window: &mut VisualTestContext, id: impl Into<ElementId>) {
    window.run_until_parked();
    let id = id.into();
    let position = window.update(|window, cx| {
        window.draw(cx).clear(cx);
        accessibility_snapshots(window)
            .iter()
            .find(|snapshot| snapshot.path().last() == Some(&id))
            .expect("visible Lab button")
            .bounds()
            .center()
    });
    window.simulate_event(MouseDownEvent {
        position,
        button: MouseButton::Left,
        click_count: 1,
        ..Default::default()
    });
    window.simulate_event(MouseUpEvent {
        position,
        button: MouseButton::Left,
        click_count: 1,
        ..Default::default()
    });
}

fn assert_picker_title(window: &mut VisualTestContext, id: &'static str, title: &str) {
    window.run_until_parked();
    window.update(|window, cx| {
        window.draw(cx).clear(cx);
        let id = ElementId::from(id);
        assert!(
            accessibility_snapshots(window)
                .iter()
                .any(|node| { node.path().last() == Some(&id) && node.value() == Some(title) })
        );
    });
}

#[test]
fn the_picker_loads_covers_on_open_and_releases_them_on_close() -> gpui::Result<()> {
    let app = TestAppContext::single();
    let (handle, home) = axlauncher_ui::test_window!(&app, |cx| {
        Palette::Dark.install(cx);
        cx.set_reduce_motion(true);
        kit::open_window(WindowOptions::default(), cx, |window, cx| {
            cx.new(|cx| LabHome::new(window, cx))
        })
    })?;
    let mut window = VisualTestContext::from_window(handle, &app);
    for _ in 0..2 {
        home.update(&mut window, |lab, cx| {
            assert!(lab.covers.is_none());
            lab.open(None, cx);
        });
        window.run_until_parked();
        let pixels = app.read(|cx| {
            let covers = home.read(cx).covers.as_ref().unwrap();
            covers.each_ref().map(|cover| cover.read(cx).pixels())
        });
        assert!(pixels.iter().all(|image| image.upgrade().is_some()));
        home.update(&mut window, |lab, cx| lab.close(cx));
        window.update(|w, cx| w.draw(cx).clear(cx));
        window.run_until_parked();
        assert!(pixels.iter().all(|image| image.upgrade().is_none()));
    }
    app.quit();
    Ok(())
}

#[test]
fn opening_a_schematic_directly_defers_picker_images_until_back() -> gpui::Result<()> {
    let source = crate::workshop::schematic_file();
    let app = TestAppContext::single();
    let (handle, home) = axlauncher_ui::test_window!(&app, |cx| {
        Palette::Dark.install(cx);
        cx.set_reduce_motion(true);
        kit::open_window(WindowOptions::default(), cx, |window, cx| {
            cx.new(|cx| LabHome::new(window, cx))
        })
    })?;
    let mut window = VisualTestContext::from_window(handle, &app);
    home.update(&mut window, |lab, cx| {
        lab.open_schematic(source.path().to_path_buf(), None, cx)
    });
    window.run_until_parked();
    window.update(|w, cx| {
        w.draw(cx).clear(cx);
        assert!(home.read(cx).covers.is_none());
    });
    assert!(window.debug_bounds("workshop-stage").is_some());
    return_from_tool(&mut window, &home);
    window.run_until_parked();
    app.read(|cx| assert!(home.read(cx).covers.is_some()));
    app.quit();
    Ok(())
}

#[test]
fn banner_designer_exists_only_while_its_page_is_open() -> gpui::Result<()> {
    let app = TestAppContext::single();
    let (handle, home) = axlauncher_ui::test_window!(&app, |cx| {
        kit::init(cx);
        Palette::Dark.install(cx);
        cx.set_reduce_motion(true);
        kit::open_window(WindowOptions::default(), cx, |window, cx| {
            cx.new(|cx| LabHome::new(window, cx))
        })
    })?;
    let mut window = VisualTestContext::from_window(handle, &app);
    for animated in [false, true] {
        home.update(&mut window, |lab, cx| {
            assert!(lab.banner_designer.active().is_none());
            lab.enter(Tool::BannerDesigner, cx);
        });
        window.update(|window, cx| window.draw(cx).clear(cx));
        let editor = app.read(|cx| home.read(cx).banner_designer.active().unwrap());
        assert!(editor.upgrade().is_some());
        app.update(|cx| cx.set_reduce_motion(!animated));
        home.update(&mut window, |lab, cx| lab.back(cx));
        window.update(|window, cx| window.draw(cx).clear(cx));
        if animated {
            assert!(editor.upgrade().is_some());
            app.update(|cx| cx.set_reduce_motion(true));
            window.update(|window, cx| window.draw(cx).clear(cx));
        }
        window.run_until_parked();
        assert!(editor.upgrade().is_none());
    }
    app.quit();
    Ok(())
}

#[test]
fn recipe_generator_exists_only_while_its_page_is_open() -> gpui::Result<()> {
    let app = TestAppContext::single();
    let (handle, home) = axlauncher_ui::test_window!(&app, |cx| {
        kit::init(cx);
        Palette::Dark.install(cx);
        cx.set_reduce_motion(true);
        kit::open_window(WindowOptions::default(), cx, |window, cx| {
            cx.new(|cx| LabHome::new(window, cx))
        })
    })?;
    let mut window = VisualTestContext::from_window(handle, &app);
    for animated in [false, true] {
        home.update(&mut window, |lab, cx| {
            assert!(lab.recipe_generator.active().is_none());
            lab.enter(Tool::RecipeGenerator, cx);
        });
        window.update(|window, cx| window.draw(cx).clear(cx));
        let editor = app.read(|cx| home.read(cx).recipe_generator.active().unwrap());
        assert!(editor.upgrade().is_some());
        app.update(|cx| cx.set_reduce_motion(!animated));
        home.update(&mut window, |lab, cx| lab.back(cx));
        window.update(|window, cx| window.draw(cx).clear(cx));
        if animated {
            assert!(editor.upgrade().is_some());
            app.update(|cx| cx.set_reduce_motion(true));
            window.update(|window, cx| window.draw(cx).clear(cx));
        }
        window.run_until_parked();
        assert!(editor.upgrade().is_none());
    }
    app.quit();
    Ok(())
}
