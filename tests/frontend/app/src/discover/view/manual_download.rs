// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use axlauncher_core::desktop::events::DesktopLifecycle;
use axlauncher_ui::{
    ActiveTheme, App, AppContext, Entity, Palette, WindowOptions, kit, open_quiet_dialog,
};
use futures::FutureExt;
use gpui::{ParentElement, TestAppContext, VisualTestContext};

pub(super) fn dialog(events: DesktopEvents, cx: &mut App) -> Entity<ManualDownload> {
    let images = crate::project_content::renderer().images(cx);
    cx.new(|_| {
        ManualDownload::new(
            Provider::Modrinth,
            "project".into(),
            "Mod".into(),
            (events, None, images),
        )
    })
}

fn key(release: &str) -> DependencyKey {
    (release.into(), "1.21.1".into(), Some("fabric".into()))
}

#[test]
fn returning_to_the_same_choice_rejects_late_success_and_failure() {
    let mut app = TestAppContext::single();
    let lifecycle = DesktopLifecycle::start().unwrap();
    for late in [Ok(Lookup::Dependencies(vec![])), Err("old error".into())] {
        let body = app.update(|cx| dialog(lifecycle.events(), cx));
        body.update(&mut app, |view, cx| {
            let (first, a) = view.begin_dependencies(key("a"), true).unwrap();
            let (middle, b) = view.begin_dependencies(key("b"), true).unwrap();
            let (current, mut active) = view.begin_dependencies(key("a"), true).unwrap();
            assert_eq!(cancelled(a).now_or_never(), Some(()));
            assert_eq!(cancelled(b).now_or_never(), Some(()));
            view.finish_dependencies(&first, late, cx);
            view.finish_dependencies(&middle, Err("superseded".into()), cx);
            assert!(matches!(view.dependencies, Dependencies::Loading { .. }));
            assert!(view.dependencies.resolved().is_none());
            assert_eq!(active.try_recv(), Ok(None));
            view.finish_dependencies(&current, Ok(Lookup::Dependencies(vec![])), cx);
            assert!(matches!(view.dependencies.resolved(), Some([])));
            assert_eq!(cancelled(active).now_or_never(), Some(()));
        });
    }
    app.quit();
}

#[test]
fn settled_choices_ignore_old_and_duplicate_replies_without_notifying() {
    let mut app = TestAppContext::single();
    let lifecycle = DesktopLifecycle::start().unwrap();
    for success in [true, false] {
        let body = app.update(|cx| dialog(lifecycle.events(), cx));
        let result = if success {
            Ok(Lookup::Dependencies(vec![]))
        } else {
            Err("new error".into())
        };
        let (old, winner) = body.update(&mut app, |view, cx| {
            let (old, _) = view.begin_dependencies(key("a"), true).unwrap();
            let (_, middle) = view.begin_dependencies(key("b"), true).unwrap();
            let (winner, _) = view.begin_dependencies(key("a"), true).unwrap();
            assert_eq!(cancelled(middle).now_or_never(), Some(()));
            view.finish_dependencies(&winner, result, cx);
            (old, winner)
        });
        let _observer = app.update(|cx| cx.observe(&body, |_, _| panic!("stale reply notified")));
        body.update(&mut app, |view, cx| {
            view.finish_dependencies(&old, Ok(Lookup::Dependencies(vec![])), cx);
            view.finish_dependencies(&old, Err("old error".into()), cx);
            view.finish_dependencies(&winner, Err("duplicate".into()), cx);
            assert!(view.begin_dependencies(key("a"), true).is_none());
            assert_eq!(view.dependencies.resolved().is_some(), success);
            assert!(
                success
                    || matches!(
                        &view.dependencies,
                        Dependencies::Failed(error) if error == "new error"
                    )
            );
        });
    }
    app.quit();
}

#[test]
fn changes_retire_only_the_dependency_request_and_preserve_page_loading() {
    let mut app = TestAppContext::single();
    let lifecycle = DesktopLifecycle::start().unwrap();
    let body = app.update(|cx| dialog(lifecycle.events(), cx));
    body.update(&mut app, |view, cx| {
        let (sender, mut page) = oneshot::channel();
        view.loading = Some(sender);
        let (old, mut pending) = view.begin_dependencies(key("a"), true).unwrap();
        assert!(view.begin_dependencies(key("a"), true).is_none());
        assert_eq!(pending.try_recv(), Ok(None));
        assert!(view.begin_dependencies(key("root-only"), false).is_none());
        assert_eq!(cancelled(pending).now_or_never(), Some(()));
        view.finish_dependencies(&old, Err("old error".into()), cx);
        assert!(matches!(view.dependencies.resolved(), Some([])));

        let (next, pending) = view.begin_dependencies(key("a"), true).unwrap();
        view.refresh_dependencies(cx);
        assert_eq!(cancelled(pending).now_or_never(), Some(()));
        view.finish_dependencies(&next, Ok(Lookup::Dependencies(vec![])), cx);
        assert!(view.resolved_for.is_none());
        assert!(matches!(view.dependencies, Dependencies::Idle));
        assert_eq!(page.try_recv(), Ok(None));
        view.dismiss(cx);
        assert_eq!(cancelled(page).now_or_never(), Some(()));
        view.finish_page(Err("late page".into()), cx);
        assert!(view.error.is_none());
    });
    app.quit();
}

#[test]
fn closing_and_reopening_a_dialog_cancels_only_its_own_lookup() -> gpui::Result<()> {
    let app = TestAppContext::single();
    let lifecycle = DesktopLifecycle::start()?;
    let (handle, _) = axlauncher_ui::test_window!(&app, |cx| {
        Palette::Dark.install(cx);
        cx.set_reduce_motion(false);
        kit::open_window(WindowOptions::default(), cx, |_, cx| cx.new(|_| kit::Empty))
    })?;
    let mut window = VisualTestContext::from_window(handle, &app);
    let open = |window: &mut axlauncher_ui::Window, cx: &mut App| {
        let body = dialog(lifecycle.events(), cx);
        let weak = body.downgrade();
        let (_, pending) = body.update(cx, |view, _| {
            view.begin_dependencies(key("a"), true).unwrap()
        });
        open_quiet_dialog(window, cx, move |surface, _, _| {
            let dismiss = body.clone();
            surface
                .on_close(move |_, _, cx| dismiss.update(cx, ManualDownload::dismiss))
                .child(body.clone())
        });
        (weak, pending)
    };
    let (other, mut live) = window.update(open);
    let duration = app.read(|cx| cx.theme().motion_tokens().duration_normal);
    for _ in 0..2 {
        let (body, mut pending) = window.update(open);
        window.update(|window, cx| window.draw(cx).clear(cx));
        app.executor().advance_clock(duration);
        window.update(|window, cx| window.draw(cx).clear(cx));
        assert_eq!(pending.try_recv(), Ok(None));
        window.simulate_keystrokes("escape");
        assert!(body.upgrade().is_some());
        assert_eq!(cancelled(pending).now_or_never(), Some(()));
        window.update(|window, cx| window.draw(cx).clear(cx));
        app.executor().advance_clock(duration);
        window.update(|window, cx| window.draw(cx).clear(cx));
        app.run_until_parked();
        assert!(body.upgrade().is_none());
        assert!(other.upgrade().is_some());
        assert_eq!(live.try_recv(), Ok(None));
    }
    app.quit();
    Ok(())
}

fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(|item| (*item).to_owned()).collect()
}

#[test]
fn only_a_completed_lookup_can_authorize_a_root_only_save() {
    assert!(Dependencies::Idle.resolved().is_none());
    assert!(Dependencies::Failed("offline".into()).resolved().is_none());
    assert!(matches!(
        Dependencies::Ready(Vec::new()).resolved(),
        Some([])
    ));
}

#[test]
fn choices_follow_the_newest_stable_release_and_the_chosen_game_version() {
    // Newest first, as the catalog lists them.
    let (alpha_games, alpha_loaders) = (strings(&["26.3"]), strings(&["fabric"]));
    let (stable_games, stable_loaders) = (strings(&["1.21.1"]), strings(&["fabric", "neoforge"]));
    let (old_games, old_loaders) = (strings(&["1.20.1"]), strings(&["forge"]));
    let releases = [
        ReleaseFacts {
            games: &alpha_games,
            loaders: &alpha_loaders,
            stable: false,
        },
        ReleaseFacts {
            games: &stable_games,
            loaders: &stable_loaders,
            stable: true,
        },
        ReleaseFacts {
            games: &old_games,
            loaders: &old_loaders,
            stable: true,
        },
    ];
    assert_eq!(game_choices(&releases), ["26.3", "1.21.1", "1.20.1"]);
    // A pre-release never decides the default while a stable release exists.
    assert_eq!(default_game(&releases).as_deref(), Some("1.21.1"));
    assert_eq!(
        loader_choices(&releases, Some("1.21.1")),
        ["fabric", "neoforge"]
    );
    assert_eq!(loader_choices(&releases, Some("1.20.1")), ["forge"]);
    assert!(loader_choices(&releases, None).is_empty());
    assert_eq!(
        pick_release(&releases, Some("1.21.1"), Some("neoforge")),
        Some(1)
    );
    assert_eq!(
        pick_release(&releases, Some("26.3"), Some("fabric")),
        Some(0)
    );
    assert_eq!(pick_release(&releases, Some("1.21.1"), Some("forge")), None);
}

#[test]
fn environment_and_loader_tags_are_not_offered_as_game_versions() {
    let (games, loaders) = (
        strings(&["Client", "NeoForge", "1.21.1", "Server"]),
        strings(&["NeoForge"]),
    );
    let releases = [ReleaseFacts {
        games: &games,
        loaders: &loaders,
        stable: true,
    }];
    assert_eq!(game_choices(&releases), ["1.21.1"]);
    assert_eq!(default_game(&releases).as_deref(), Some("1.21.1"));
}

#[test]
fn game_versions_sort_by_number_and_leave_out_snapshots() {
    let games = strings(&[
        "1.21.9",
        "1.21.11",
        "1.20.5-Snapshot",
        "26.1",
        "1.21.10",
        "1.21",
    ]);
    let loaders = strings(&["fabric"]);
    let releases = [ReleaseFacts {
        games: &games,
        loaders: &loaders,
        stable: true,
    }];
    assert_eq!(
        game_choices(&releases),
        ["26.1", "1.21.11", "1.21.10", "1.21.9", "1.21"]
    );
}

#[test]
fn a_stable_release_wins_over_a_newer_pre_release_for_the_same_choice() {
    let (games, loaders) = (strings(&["1.21.1"]), strings(&["fabric"]));
    let releases = [
        ReleaseFacts {
            games: &games,
            loaders: &loaders,
            stable: false,
        },
        ReleaseFacts {
            games: &games,
            loaders: &loaders,
            stable: true,
        },
    ];
    assert_eq!(
        pick_release(&releases, Some("1.21.1"), Some("fabric")),
        Some(1)
    );
    let only_beta = [ReleaseFacts {
        games: &games,
        loaders: &loaders,
        stable: false,
    }];
    assert_eq!(
        pick_release(&only_beta, Some("1.21.1"), Some("fabric")),
        Some(0)
    );
}
