// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

#[cfg(debug_assertions)]
use super::*;

#[cfg(debug_assertions)]
#[test]
fn admission_releases_the_install_guard_before_requesting_close() {
    use axlauncher_core::desktop::{bootstrap::content_client, events::DesktopLifecycle};
    use axlauncher_state::profile::{self, Game};
    use axlauncher_storage::{DataDir, DataPath};
    use axlauncher_ui::{WindowOptions, kit};
    use gpui::{TestAppContext, VisualTestContext};
    use std::cell::Cell;

    let root = tempfile::tempdir().unwrap();
    let data = DataDir::isolated(root.path()).unwrap();
    let profiles = data.path(DataPath::Profiles);
    profile::create(profiles, "Mods", Game::new("1.21.1")).unwrap();
    let instance = ContentInstance::new(&profile::discover(profiles).instances.remove(0));
    let lifecycle = DesktopLifecycle::start().unwrap();
    let service = content_client(&lifecycle.events()).bind(data);
    let app = TestAppContext::single();
    let (handle, review) = axlauncher_ui::test_window!(&app, |cx| {
        kit::init(cx);
        kit::open_window(WindowOptions::default(), cx, |window, cx| {
            let request = ReviewRequest {
                instance,
                service,
                kind: ResourceKind::Mod,
                roots: Vec::new(),
                analysis: Some(Analysis::plan(std::future::pending())),
                target: ReviewTarget {
                    name: "Mods".into(),
                    detail: String::new(),
                },
                labels: BTreeMap::new(),
                images: crate::project_content::renderer().images(cx),
            };
            let ui = crate::ui_scheduler::ui_scheduler(cx);
            cx.new(|cx| Review::new(request, ui, Rc::new(|_, _| ()), window, cx))
        })
    })
    .unwrap();
    let closed = Rc::new(Cell::new(false));
    let observed = closed.clone();
    let _subscription = app.update(|cx| {
        cx.subscribe(&review, move |view, event: &ReviewEvent, cx| {
            assert!(matches!(event, ReviewEvent::Close));
            assert!(!view.read(cx).is_installing());
            observed.set(true);
        })
    });
    let mut window = VisualTestContext::from_window(handle, &app);
    window.update(|window, cx| {
        review.update(cx, |view, cx| {
            view.state = State::Installing;
            assert!(view.is_installing());
            view.close_after_admission(Ok(()), window, cx);
        });
    });
    assert!(closed.get());
    app.quit();
}
