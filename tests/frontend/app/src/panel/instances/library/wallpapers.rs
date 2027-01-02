// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::super::tests::{click, library_window, wait_for};
use super::*;
use axlauncher_content_render::ContentRenderer;
use axlauncher_core::desktop::events::DesktopLifecycle;
use axlauncher_ui::{accessibility_snapshots, size};
use gpui::VisualTestContext;

fn fixture<View: 'static>(cx: &mut Context<'_, View>) -> Gallery {
    let mut gallery = Gallery::new(cx);
    let root = "/content/dam/minecraftnet/games/minecraft";
    let items = [
        "Deep Freeze",
        "Caves & Cliffs part II",
        "Boat Trip",
        "Mining",
    ]
    .into_iter()
    .enumerate()
    .map(|(n, title)| {
        Wallpaper::from_slide(
            title.into(),
            &format!("{root}/thumb.png"),
            &format!("{root}/{n}.zip"),
        )
        .unwrap()
    })
    .collect();
    gallery.images = ContentRenderer::new(|_| async {
        Ok(include_bytes!("../../../../../../../frontend/ui/assets/loaders/fabric.png").to_vec())
    })
    .images(cx);
    gallery.receive(Ok(items), cx);
    gallery
}

fn install_gallery(view: &mut RootView, cx: &mut Context<'_, RootView>) -> (ContentImages, String) {
    let gallery = fixture(cx);
    let url = gallery.items[0].preview().to_owned();
    let images = gallery.images.clone();
    view.library.wallpapers = gallery;
    cx.notify();
    (images, url)
}

#[test]
fn picker_shows_official_names_at_bottom_right_and_escape_cancels_the_selection() {
    let temp = tempfile::tempdir().unwrap();
    let lifecycle = DesktopLifecycle::start().unwrap();
    let (mut app, view, mut window) = library_window(temp.path(), &lifecycle);
    window.simulate_resize(size(px(1080.), px(980.)));
    click(&mut window, "tile-cover:Alpha");
    click(&mut window, "instance-detail-settings");
    wait_for(&mut window, "official-wallpapers");
    view.update(&mut window, |view, cx| {
        assert!(view.library.wallpapers.items.is_empty());
        assert!(!view.library.wallpapers.busy());
        view.library.wallpapers.set(Status::Loading, cx);
    });
    click(&mut window, "official-wallpapers");
    wait_for(&mut window, "wallpaper-placeholder:0");
    let pending = gallery_layout(
        &mut window,
        "wallpaper-placeholder:0",
        "wallpaper-placeholder:3",
    );
    let (images, url) = view.update(&mut window, install_gallery);
    wait_for(&mut window, "wallpaper-image:Deep Freeze");
    let thumb = crate::tests::watch_image(&mut app, images, url);
    assert!(thumb.upgrade().is_some());
    assert!(window.debug_bounds("wallpaper-placeholder:0").is_none());
    assert_eq!(
        pending,
        gallery_layout(&mut window, "wallpaper:Deep Freeze", "wallpaper:Mining")
    );
    assert_keyboard_focus(&mut window);
    view.update(&mut window, |view, cx| {
        let task = cx.spawn(async |_, _| std::future::pending().await);
        view.library.wallpapers.set(
            Status::Downloading {
                title: "Deep Freeze".into(),
                _task: task,
            },
            cx,
        );
    });
    window.simulate_keystrokes("escape");
    wait_for(&mut window, "instance-settings");
    assert!(window.debug_bounds("wallpapers-grid").is_none());
    assert!(thumb.upgrade().is_none());
    app.read(|cx| {
        let view = view.read(cx);
        assert!(!view.library.wallpapers.busy());
        let entry = view.instances.selected().unwrap();
        assert!(
            !InstanceArt::Cover
                .path(entry.location().directory())
                .exists()
        );
    });
    app.quit();
}

fn gallery_layout(
    window: &mut VisualTestContext,
    first: &'static str,
    fourth: &'static str,
) -> [gpui::Size<Pixels>; 2] {
    [640., 1080.].map(|width| {
        window.simulate_resize(size(px(width), px(780.)));
        window.run_until_parked();
        window.update(|w, cx| w.draw(cx).clear(cx));
        let first = window.debug_bounds(first).unwrap();
        let fourth = window.debug_bounds(fourth).unwrap();
        assert_eq!(first.top() == fourth.top(), width > 1000.);
        if window.debug_bounds("wallpaper:Deep Freeze").is_some() {
            assert_captions(window);
        }
        first.size
    })
}

fn assert_captions(window: &mut VisualTestContext) {
    for (tile, title) in [
        ("wallpaper:Deep Freeze", "wallpaper-title:Deep Freeze"),
        (
            "wallpaper:Caves & Cliffs part II",
            "wallpaper-title:Caves & Cliffs part II",
        ),
    ] {
        let bounds = window.debug_bounds(tile).unwrap();
        let caption = window.debug_bounds(title).unwrap();
        assert!(caption.left() >= bounds.left() && caption.top() > bounds.center().y);
        assert!((px(2.)..px(14.)).contains(&(bounds.right() - caption.right())));
        assert!((px(2.)..px(14.)).contains(&(bounds.bottom() - caption.bottom())));
    }
}

fn assert_keyboard_focus(window: &mut VisualTestContext) {
    for _ in 0..6 {
        window.simulate_keystrokes("tab");
        window.update(|w, cx| w.draw(cx).clear(cx));
        if window.update(|w, _| wallpaper_focused(w)) {
            return;
        }
    }
    panic!("Tab did not reach the wallpaper button");
}

fn wallpaper_focused(window: &Window) -> bool {
    accessibility_snapshots(window).iter().any(|node| {
        node.focused() == Some(true) && node.label() == Some("Deep Freeze") && node.visible()
    })
}

#[test]
fn enter_applies_the_focused_wallpaper_once() {
    use std::cell::RefCell;

    let temp = tempfile::tempdir().unwrap();
    let lifecycle = DesktopLifecycle::start().unwrap();
    let (app, view, mut window) = library_window(temp.path(), &lifecycle);
    window.run_until_parked();
    let gallery = view.update(&mut window, |_, cx| fixture(cx));
    let selected = Rc::new(RefCell::new(Vec::new()));
    let chosen = selected.clone();
    window.update(|w, cx| {
        open_quiet_dialog(w, cx, move |dialog, w, cx| {
            let chosen = chosen.clone();
            let body = gallery.grid(
                w,
                cx,
                move |item, _, _| chosen.borrow_mut().push(item.title().to_owned()),
                |_, _, _| (),
            );
            dialog
                .width(dialog_width(w))
                .on_ok(|_, _, _| false)
                .child(body)
        });
    });
    wait_for(&mut window, "wallpaper:Deep Freeze");
    assert_keyboard_focus(&mut window);
    window.simulate_keystrokes("enter");
    window.simulate_event(gpui::KeyUpEvent {
        keystroke: gpui::Keystroke::parse("enter").unwrap(),
    });
    assert_eq!(selected.borrow().as_slice(), ["Deep Freeze"]);
    app.quit();
}

#[test]
fn failed_refresh_preserves_the_previous_collection() {
    let mut app = gpui::TestAppContext::single();
    let gallery = app.new(fixture::<Gallery>);
    gallery.update(&mut app, |gallery, cx| {
        assert!(gallery.fresh(Instant::now()));
        assert!(!gallery.fresh(Instant::now() + Duration::from_hours(25)));
        gallery.receive(Err(WallpaperError::Unavailable), cx);
        assert_eq!(gallery.items[0].title(), "Deep Freeze");
        assert!(matches!(
            gallery.status,
            Status::Failed("wallpapers.failed")
        ));
        assert!(!gallery.busy());
    });
    app.quit();
}
