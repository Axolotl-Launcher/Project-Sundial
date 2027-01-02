// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::{Bounds, WindowBounds, size};
#[cfg(feature = "test-support")]
use crate::{Modifiers, Pixels, Role, kit::VisualTestContext};

#[test]
fn shell_options_keep_the_window_name_and_hand_the_bar_to_the_app() {
    let bounds = Bounds::new(crate::Point::default(), size(px(1200.), px(800.)));
    let options = shell_window_options(
        "Axolotl",
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            app_id: Some("axolotl".into()),
            ..Default::default()
        },
    );
    let titlebar = options.titlebar.expect("the shell configures a title bar");
    assert_eq!(
        titlebar.title.as_ref().map(|title| title.as_ref()),
        Some("Axolotl")
    );
    assert!(titlebar.appears_transparent);
    assert_eq!(
        titlebar.traffic_light_position,
        Some(point(TRAFFIC_LIGHT_X, TRAFFIC_LIGHT_Y))
    );
    assert!(options.app_owns_titlebar_drag);
    assert_eq!(options.app_id.as_deref(), Some("axolotl"));
    assert_eq!(options.window_bounds, Some(WindowBounds::Windowed(bounds)));
    let linux = cfg!(target_os = "linux");
    assert_eq!(
        options.window_decorations,
        linux.then_some(crate::WindowDecorations::Client)
    );
}

#[test]
fn caption_controls_fit_the_title_bar_and_traffic_lights_are_centered() {
    assert_eq!(TITLE_BAR_HEIGHT, px(44.));
    assert!(CONTROL_WIDTH >= TITLE_BAR_HEIGHT && CONTROL_WIDTH - TITLE_BAR_HEIGHT <= px(4.));
    assert_eq!(title_tools::TOOL_HEIGHT, px(34.));
    assert!(title_tools::TOOL_HEIGHT < TITLE_BAR_HEIGHT);
    assert_eq!(TRAFFIC_LIGHT_Y * 2. + px(14.), TITLE_BAR_HEIGHT);
}

#[cfg(feature = "test-support")]
#[derive(Default)]
struct TitleBarFixture {
    detail: bool,
}

#[cfg(feature = "test-support")]
const CLOSE_WINDOW: &str = "Close Window";
#[cfg(feature = "test-support")]
const EXIT_FULL_SCREEN: &str = "Exit Full Screen";

#[cfg(feature = "test-support")]
impl crate::Render for TitleBarFixture {
    fn render(
        &mut self,
        window: &mut Window,
        cx: &mut crate::Context<'_, Self>,
    ) -> impl IntoElement {
        let trail = breadcrumb([breadcrumb_item("current-page", "Home", true, cx)], cx);
        shell_title_bar(
            "Axolotl",
            Some(TitleNavigation {
                back: self.detail.then(|| {
                    crate::square_icon_button(
                        "go-back",
                        crate::DesignIcon::ArrowLeft,
                        "Back",
                        false,
                        cx,
                    )
                }),
                trail,
            }),
            Vec::new(),
            [CLOSE_WINDOW, EXIT_FULL_SCREEN],
            (NavigationLayout::Sidebar.frame(true, window, cx), None),
            window,
            cx,
        )
    }
}

#[cfg(feature = "test-support")]
#[test]
fn shell_title_bar_shows_functional_fullscreen_controls_only_on_macos() -> crate::kit::Result<()> {
    use crate::kit::{AppContext, TestAppContext};

    let app = TestAppContext::single();
    let (handle, _) = crate::test_window!(&app, |cx| {
        crate::Palette::Dark.install(cx);
        let options = shell_window_options("Axolotl", WindowOptions::default());
        crate::kit::open_window(options, cx, |_, cx| cx.new(|_| TitleBarFixture::default()))
    })?;
    let mut window = VisualTestContext::from_window(handle, &app);
    assert_eq!(fullscreen_button_bounds(&mut window), [None, None]);

    window.update(|window, _| window.toggle_fullscreen());
    let [close, exit] = fullscreen_button_bounds(&mut window);
    if cfg!(target_os = "macos") {
        let close = close.expect("the title bar offers Close Window");
        let exit = exit.expect("the title bar offers Exit Full Screen");
        assert!(close.left() >= TRAFFIC_LIGHT_INSET && exit.left() >= TRAFFIC_LIGHT_INSET);

        window.simulate_click(exit.center(), Modifiers::default());
        window.update(|window, _| assert!(!window.is_fullscreen()));
        assert_eq!(fullscreen_button_bounds(&mut window), [None, None]);

        window.update(|window, _| window.toggle_fullscreen());
        let [close, _] = fullscreen_button_bounds(&mut window);
        let close = close.expect("the title bar restores Close Window on reentry");
        window.simulate_click(close.center(), Modifiers::default());
        app.update(|cx| assert!(cx.windows().is_empty()));
    } else {
        assert_eq!([close, exit], [None, None]);
    }
    app.quit();
    Ok(())
}

#[cfg(feature = "test-support")]
fn fullscreen_button_bounds(window: &mut VisualTestContext) -> [Option<Bounds<Pixels>>; 2] {
    window.update(|window, cx| {
        window.draw(cx).clear(cx);
        let buttons = crate::accessibility_snapshots(window);
        [CLOSE_WINDOW, EXIT_FULL_SCREEN].map(|label| {
            buttons
                .iter()
                .find(|button| button.role() == Some(Role::Button) && button.label() == Some(label))
                .map(crate::kit::base::test_support::ElementSnapshot::bounds)
        })
    })
}

#[cfg(all(feature = "test-support", debug_assertions))]
#[test]
fn back_button_reverses_without_moving_the_brand_or_divider() -> crate::kit::Result<()> {
    use crate::kit::{AppContext, TestAppContext};
    use std::time::Duration;
    let app = TestAppContext::single();
    let (handle, view) = crate::test_window!(&app, |cx| {
        crate::Palette::Dark.install(cx);
        cx.set_reduce_motion(false);
        crate::kit::open_window(WindowOptions::default(), cx, |_, cx| {
            cx.new(|_| TitleBarFixture::default())
        })
    })?;
    let mut window = VisualTestContext::from_window(handle, &app);
    let frame = |window: &mut VisualTestContext, ms| {
        app.executor().advance_clock(Duration::from_millis(ms));
        window.update(|w, cx| w.draw(cx).clear(cx));
        window
            .debug_bounds("title-back-slot")
            .map_or(px(0.), |b| b.size.width)
    };
    let show = |window: &mut VisualTestContext, detail| {
        view.update(window, |bar, cx| {
            bar.detail = detail;
            cx.notify();
        });
        frame(window, 0)
    };
    assert_eq!(frame(&mut window, 0), px(0.));
    let brand = window.debug_bounds("shell-title-bar-brand").unwrap();
    let divider = window.debug_bounds("title-path-divider").unwrap();
    assert_eq!(divider.left() - brand.right(), px(10.));
    assert_eq!(show(&mut window, true), px(0.));
    let entering = frame(&mut window, 48);
    let full = frame(&mut window, 260);
    assert!(entering > px(0.) && entering < full);
    assert_eq!(show(&mut window, false), full);
    let leaving = frame(&mut window, 45);
    assert!(leaving > px(0.) && leaving < full);
    assert_eq!(show(&mut window, true), leaving);
    assert_eq!(frame(&mut window, 260), full);
    assert_eq!(window.debug_bounds("shell-title-bar-brand"), Some(brand));
    assert_eq!(window.debug_bounds("title-path-divider"), Some(divider));
    show(&mut window, false);
    assert_eq!(frame(&mut window, 200), px(0.));
    app.quit();
    Ok(())
}
