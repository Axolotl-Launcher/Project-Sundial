// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::time::Duration;

use super::{
    Page,
    sidebar::{FOOTER, PRIMARY},
};
use axlauncher_ui::{
    AppContext, Button, Context, ElementId, IntoElement, Palette, ParentElement, Pixels, Point,
    Render, Role, Styled, Window, WindowOptions, accessibility_snapshots, div, h_flex, kit,
    navigation_rail, navigation_tile, px, v_flex,
};
use gpui::{
    Bounds, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, TestAppContext,
    VisualTestContext, WindowBounds, size,
};

struct SidebarFixture {
    active: Page,
}

impl SidebarFixture {
    fn tile(&self, page: Page, cx: &Context<'_, Self>) -> axlauncher_ui::AnyElement {
        navigation_tile(
            ElementId::Name(page.navigation_id().into()),
            page.sidebar_icon(),
            page.label(cx),
            self.active == page,
            cx,
        )
        .on_click(cx.listener(move |this, _, _, cx| {
            this.active = page;
            cx.notify();
        }))
        .into_any_element()
    }
}

impl Render for SidebarFixture {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let frame = axlauncher_ui::NavigationLayout::Sidebar.frame(window, cx);
        let primary = PRIMARY.map(|page| self.tile(page, cx));
        let footer = FOOTER.iter().map(|page| self.tile(*page, cx));
        h_flex()
            .size_full()
            .child(navigation_rail("main-sidebar", frame, primary, footer))
    }
}

#[test]
fn sidebar_uses_navigation_rail_tiles_and_updates_active_page() -> gpui::Result<()> {
    let app = TestAppContext::single();
    let (handle, fixture) = axlauncher_ui::test_window!(&app, |cx| {
        Palette::Dark.install(cx);
        let bounds = WindowBounds::Windowed(Bounds::centered(None, size(px(800.), px(600.)), cx));
        kit::open_window(
            WindowOptions {
                window_bounds: Some(bounds),
                ..Default::default()
            },
            cx,
            |_, cx| cx.new(|_| SidebarFixture { active: Page::Home }),
        )
    })?;
    let mut window = VisualTestContext::from_window(handle, &app);
    window.run_until_parked();

    let (instances_center, settings_center) = window.update(|window, cx| {
        window.draw(cx).clear(cx);
        assert_rail_geometry(window)
    });

    click_point(&mut window, instances_center);
    window.update(|window, cx| {
        window.draw(cx).clear(cx);
        assert_eq!(fixture.read(cx).active, Page::Instances);
        assert_ne!(tile_checked(window, Page::Home), Some(true));
        assert_eq!(tile_checked(window, Page::Instances), Some(true));
    });

    let lab = window
        .update(|window, _| tile_bounds(&accessibility_snapshots(window), Page::Lab).center());
    click_point(&mut window, lab);
    window.update(|_, cx| assert_eq!(fixture.read(cx).active, Page::Lab));
    click_point(&mut window, settings_center);
    window.update(|_, cx| assert_eq!(fixture.read(cx).active, Page::Settings));

    app.quit();
    Ok(())
}

fn assert_rail_geometry(window: &Window) -> (Point<Pixels>, Point<Pixels>) {
    let snapshots = accessibility_snapshots(window);
    let rail_id = ElementId::from("main-sidebar");
    let rail = snapshots
        .iter()
        .find(|s| s.path().last() == Some(&rail_id))
        .unwrap()
        .bounds();
    assert_eq!(rail.size.width, px(72.));

    let nav_buttons: Vec<_> = snapshots
        .iter()
        .filter(|s| s.role() == Some(Role::Button))
        .collect();
    assert!(nav_buttons.len() >= 5);
    for button in &nav_buttons {
        assert_eq!(button.bounds().size.width, px(60.));
        assert_eq!(button.bounds().size.height, px(50.));
        assert_eq!(button.bounds().center().x, rail.center().x);
    }

    let instances = tile_bounds(&snapshots, Page::Instances);
    let settings = tile_bounds(&snapshots, Page::Settings);
    assert!(settings.top() > instances.bottom());
    (instances.center(), settings.center())
}

fn tile_bounds(
    snapshots: &[kit::base::test_support::ElementSnapshot],
    page: Page,
) -> Bounds<Pixels> {
    let id = ElementId::Name(page.navigation_id().into());
    snapshots
        .iter()
        .find(|s| s.path().last() == Some(&id))
        .unwrap()
        .bounds()
}

fn tile_checked(window: &Window, page: Page) -> Option<bool> {
    let id = ElementId::Name(page.navigation_id().into());
    accessibility_snapshots(window)
        .into_iter()
        .find(|s| s.path().last() == Some(&id))
        .unwrap()
        .checked()
}

fn click_point(window: &mut VisualTestContext, position: Point<Pixels>) {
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

#[cfg(debug_assertions)]
#[test]
fn sidebar_fades_the_old_page_before_the_latest_destination_rises() -> gpui::Result<()> {
    let root = crate::test_tempfile::tempdir()?;
    let data = axlauncher_storage::DataDir::isolated(root.path())?;
    let (snapshot, _lifecycle) = axlauncher_core::host_bootstrap::start(Ok(data))?;
    let app = TestAppContext::single();
    let (mut window, view) =
        crate::panel::home::home_window(&app, crate::Startup::from_snapshot(snapshot))?;
    view.update(&mut window, |root, cx| {
        root.page = Page::Settings;
        root.navigation_preferences.position =
            axlauncher_core::desktop::settings::NavigationPosition::Left;
        root.apply_navigation_layout(cx);
        cx.notify();
    });
    window.update(|w, cx| w.draw(cx).clear(cx));
    app.update(|cx| cx.set_reduce_motion(false));
    element_bounds(&mut window, "main-sidebar");
    let sidebar = window.debug_bounds("settings-sidebar").unwrap();
    let initial = layout::background_alpha(&mut window, sidebar);
    let settings = element_bounds(&mut window, "navigate-settings");
    let instances = element_bounds(&mut window, "navigate-instances");
    let discover = element_bounds(&mut window, "navigate-discover");
    click_point(&mut window, discover.center());
    window.update(|window, cx| window.draw(cx).clear(cx));
    app.executor().advance_clock(Duration::from_millis(50));
    let fading = layout::background_alpha(&mut window, sidebar);
    assert!(fading > 0. && fading < initial);
    click_point(&mut window, instances.center());
    app.read(|cx| assert_eq!(view.read(cx).page, Page::Settings));
    app.executor().advance_clock(Duration::from_millis(55));
    window.update(|window, cx| window.draw(cx).clear(cx));
    app.read(|cx| assert_eq!(view.read(cx).page, Page::Instances));

    let start = layout::title_bounds(&mut window);
    app.executor().advance_clock(Duration::from_millis(125));
    let middle = layout::title_bounds(&mut window);
    app.executor().advance_clock(Duration::from_millis(125));
    let rest = layout::title_bounds(&mut window);
    assert!(start.top() > middle.top() && middle.top() > rest.top());
    assert!(start.top() - middle.top() > middle.top() - rest.top());
    assert_eq!(element_bounds(&mut window, "navigate-instances"), instances);
    app.update(|cx| cx.set_reduce_motion(true));
    click_point(&mut window, settings.center());
    app.read(|cx| assert_eq!(view.read(cx).page, Page::Settings));
    element_bounds(&mut window, "settings-search");
    assert_eq!(window.debug_bounds("settings-sidebar"), Some(sidebar));
    app.quit();
    Ok(())
}

#[cfg(debug_assertions)]
#[path = "shell/adaptive.rs"]
mod adaptive;

#[cfg(debug_assertions)]
#[path = "shell/layout.rs"]
mod layout;

struct TooltipButtonFixture {
    hover_tooltip: bool,
    tooltip: &'static str,
    button_id: &'static str,
}

impl Render for TooltipButtonFixture {
    fn render(&mut self, _: &mut Window, _: &mut Context<'_, Self>) -> impl IntoElement {
        v_flex().size_full().items_center().justify_center().child(
            div().child(
                Button::new(self.button_id)
                    .size(px(56.))
                    .label("Go")
                    .tooltip(self.tooltip)
                    .hover_tooltip(self.hover_tooltip)
                    .tooltip_show_delay(Duration::ZERO),
            ),
        )
    }
}

#[test]
fn long_hover_tooltip_stays_centered_over_button() -> gpui::Result<()> {
    let app = TestAppContext::single();
    let mut window = open_tooltip_fixture(
        &app,
        TooltipButtonFixture {
            hover_tooltip: true,
            tooltip: "这是一段很长的悬浮提示文字，用于验证按钮上方居中显示并且多行文本也能保持居中对齐",
            button_id: "centered-tip-btn",
        },
    )?;

    let button_bounds = element_bounds(&mut window, "centered-tip-btn");
    hover_point(&mut window, button_bounds.center());
    let bubble_bounds = element_bounds(&mut window, "quiet-tooltip-bubble");

    assert!(
        bubble_bounds.size.width > button_bounds.size.width,
        "tooltip width {} should exceed trigger width {}",
        bubble_bounds.size.width,
        button_bounds.size.width,
    );
    assert!(
        bubble_bounds.size.width <= px(281.),
        "tooltip width {} should respect 280px cap",
        bubble_bounds.size.width,
    );
    let delta_x = (bubble_bounds.center().x - button_bounds.center().x).abs();
    assert!(
        delta_x <= px(1.),
        "expected tooltip center {} within 1px of button center {}",
        bubble_bounds.center().x,
        button_bounds.center().x,
    );
    app.quit();
    Ok(())
}

#[test]
fn hover_tooltip_can_be_toggled_off_on_single_button() -> gpui::Result<()> {
    let app = TestAppContext::single();
    let mut window = open_tooltip_fixture(
        &app,
        TooltipButtonFixture {
            hover_tooltip: false,
            tooltip: "Should stay hidden when disabled per button",
            button_id: "silent-tip-btn",
        },
    )?;

    let button_bounds = element_bounds(&mut window, "silent-tip-btn");
    hover_point(&mut window, button_bounds.center());

    assert!(
        find_element_bounds(&mut window, "quiet-tooltip-bubble").is_none(),
        "button with hover_tooltip(false) should not show a hover tooltip",
    );
    app.quit();
    Ok(())
}

fn open_tooltip_fixture(
    app: &TestAppContext,
    fixture: TooltipButtonFixture,
) -> gpui::Result<VisualTestContext> {
    let (handle, _) = axlauncher_ui::test_window!(&app, |cx| {
        Palette::Dark.install(cx);
        let bounds = WindowBounds::Windowed(Bounds::centered(None, size(px(800.), px(400.)), cx));
        kit::open_window(
            WindowOptions {
                window_bounds: Some(bounds),
                ..Default::default()
            },
            cx,
            |_, cx| cx.new(|_| fixture),
        )
    })?;
    let window = VisualTestContext::from_window(handle, app);
    window.run_until_parked();
    Ok(window)
}

fn hover_point(window: &mut VisualTestContext, position: Point<Pixels>) {
    window.simulate_event(MouseMoveEvent {
        position,
        ..Default::default()
    });
    window.run_until_parked();
}

fn element_bounds(window: &mut VisualTestContext, name: &'static str) -> Bounds<Pixels> {
    find_element_bounds(window, name)
        .unwrap_or_else(|| panic!("expected snapshot for element `{name}`"))
}

fn find_element_bounds(
    window: &mut VisualTestContext,
    name: &'static str,
) -> Option<Bounds<Pixels>> {
    let id = ElementId::Name(name.into());
    window.update(|window, cx| {
        window.draw(cx).clear(cx);
        accessibility_snapshots(window)
            .into_iter()
            .find(|snapshot| snapshot.path().last() == Some(&id))
            .map(|snapshot| snapshot.bounds())
    })
}

#[cfg(debug_assertions)]
#[path = "shell/creation.rs"]
mod creation;

#[test]
fn settings_categories_keep_the_theme_draft_and_fit_narrow_windows() -> gpui::Result<()> {
    let root = crate::test_tempfile::tempdir()?;
    let data = axlauncher_storage::DataDir::isolated(root.path())?;
    let (snapshot, _lifecycle) = axlauncher_core::host_bootstrap::start(Ok(data))?;
    let app = TestAppContext::single();
    let (handle, view) = axlauncher_ui::test_window!(&app, |cx| {
        Palette::Dark.install(cx);
        cx.set_reduce_motion(true);
        kit::open_window(WindowOptions::default(), cx, |window, cx| {
            cx.new(|cx| super::RootView::new(crate::Startup::from_snapshot(snapshot), window, cx))
        })
    })?;
    let mut window = VisualTestContext::from_window(handle, &app);
    window.simulate_resize(size(px(720.), px(560.)));
    let settings = element_bounds(&mut window, "navigate-settings");
    click_point(&mut window, settings.center());
    let light = element_bounds(&mut window, "settings.theme.light");
    click_point(&mut window, light.center());
    for (tab, item) in [
        ("instance-settings.runtime", "configure-global-memory"),
        ("settings.directories", "minecraft-roots-status"),
        ("connections.title", "connections.sakura"),
        ("settings.network", "download-connections"),
        ("settings.general", "settings-save"),
    ] {
        let category = element_bounds(&mut window, tab);
        assert!(category.right() <= px(720.));
        click_point(&mut window, category.center());
        let button = element_bounds(&mut window, item);
        assert!(
            button.left() > category.right() && button.right() <= px(720.),
            "{item} {button:?}"
        );
    }
    #[cfg(debug_assertions)]
    layout::assert_settings_motion(&app, &mut window);
    #[cfg(debug_assertions)]
    layout::assert_settings_search(&mut window, &view);
    app.read(|cx| {
        assert_eq!(
            view.read(cx).theme,
            axlauncher_core::desktop::settings::ThemeChoice::Light
        )
    });
    app.quit();
    Ok(())
}
