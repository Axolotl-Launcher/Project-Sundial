// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_core::desktop::downloads::{StageKind, StageState};
use axlauncher_core::desktop::events::DesktopLifecycle;
use axlauncher_core::desktop::installation::{InstallRequest, InstallTarget};
use axlauncher_core::desktop::settings::SettingsSnapshot;
use axlauncher_state::profile::Game;
use axlauncher_storage::DataDir;
use axlauncher_ui::{Element, ElementId, IntoElement};
use gpui::TestAppContext;

use super::{render_stage, stage_status_key};

#[test]
fn a_running_stage_shows_cancellation_while_the_task_settles() {
    assert_eq!(
        stage_status_key(StageState::Running, true),
        "downloads.cancelling"
    );
    assert_eq!(
        stage_status_key(StageState::Running, false),
        "downloads.running"
    );
    assert_eq!(
        stage_status_key(StageState::Pending, true),
        "downloads.stage.pending"
    );
    assert_eq!(
        stage_status_key(StageState::Done, true),
        "downloads.completed"
    );
}

#[test]
fn stage_rows_scope_the_repeated_accessibility_labels() {
    let lifecycle = DesktopLifecycle::start().unwrap();
    let events = lifecycle.events();
    let center = events.download_center();
    let root = tempfile::tempdir().unwrap();
    let data = DataDir::isolated(root.path()).unwrap();
    let kinds = [
        StageKind::GameMetadata,
        StageKind::GameFiles,
        StageKind::JavaRuntime,
    ];
    let target = InstallTarget::for_game(&Game::new("1.21.11")).unwrap();
    let request = InstallRequest::new(
        &data,
        target,
        SettingsSnapshot::download_options(None),
        &events,
    )
    .unwrap();
    assert!(request.install(root.path()).is_err());
    let tasks = center.snapshot().1;
    let stages = tasks.first().unwrap().stages();

    let app = TestAppContext::single();
    app.update(|cx| {
        axlauncher_ui::kit::init(cx);
        let ids: Vec<_> = stages
            .iter()
            .filter(|stage| kinds.contains(&stage.kind()))
            .map(|&stage| {
                render_stage(stage, false, false, (0, false), None, cx)
                    .into_element()
                    .id()
            })
            .collect();
        let expected =
            kinds.map(|kind| Some(ElementId::named_usize("download-stage", kind as usize)));
        assert_eq!(ids, expected);
    });
    app.quit();
}

struct RunningRow;

impl axlauncher_ui::Render for RunningRow {
    fn render(
        &mut self,
        window: &mut axlauncher_ui::Window,
        cx: &mut axlauncher_ui::Context<'_, Self>,
    ) -> impl IntoElement {
        use axlauncher_ui::prelude::*;
        let phase = super::super::artwork::sweep_phase(window, cx);
        let row = |kind| super::stage_row(kind, StageState::Running, (1, false), phase, cx);
        axlauncher_ui::v_flex()
            .w_full()
            .child(row(StageKind::PackFiles))
            .when(phase.is_some_and(|p| p >= 0.4), |rows| {
                rows.child(row(StageKind::GameFiles))
            })
    }
}

#[test]
fn running_highlight_moves_and_respects_reduced_motion() -> gpui::Result<()> {
    use axlauncher_ui::{AppContext, WindowOptions, kit};
    let app = TestAppContext::single();
    let (handle, _) = axlauncher_ui::test_window!(&app, |cx| {
        kit::init(cx);
        cx.set_reduce_motion(false);
        kit::open_window(WindowOptions::default(), cx, |_, cx| cx.new(|_| RunningRow))
    })?;
    let mut test = gpui::VisualTestContext::from_window(handle, &app);
    let draw = |test: &mut gpui::VisualTestContext| {
        test.update(|window, cx| {
            window.refresh();
            window.draw(cx).clear(cx);
        });
        test.debug_bounds("download-sweep")
    };
    let start = draw(&mut test).unwrap();
    app.executor()
        .advance_clock(std::time::Duration::from_millis(900));
    let next = draw(&mut test).unwrap();
    assert!(next.left() > start.left());
    test.update(|window, _| {
        let ratio = f32::from(next.size.width) / f32::from(window.viewport_size().width);
        assert!((0.61..0.63).contains(&ratio), "{ratio}");
        let width = f32::from(next.size.width) * window.scale_factor();
        let bars: Vec<_> = window
            .painted_quads()
            .into_iter()
            .filter(|quad| (quad.bounds.size.width.as_f32() - width).abs() < 1.)
            .map(|quad| quad.bounds.origin.x)
            .collect();
        assert_eq!(bars.len(), 2);
        assert_eq!(bars[0], bars[1]);
    });
    app.update(|cx| cx.set_reduce_motion(true));
    assert!(draw(&mut test).is_none());
    app.quit();
    Ok(())
}

struct Stripes;

impl axlauncher_ui::Render for Stripes {
    fn render(
        &mut self,
        _: &mut axlauncher_ui::Window,
        cx: &mut axlauncher_ui::Context<'_, Self>,
    ) -> impl IntoElement {
        use axlauncher_ui::prelude::*;
        axlauncher_ui::v_flex().w_full().children(
            [
                (StageKind::PackFiles, StageState::Running),
                (StageKind::GameFiles, StageState::Pending),
                (StageKind::JavaRuntime, StageState::Pending),
            ]
            .into_iter()
            .enumerate()
            .map(|(i, (kind, state))| super::stage_row(kind, state, (i, i == 2), None, cx)),
        )
    }
}

#[test]
fn only_the_final_stripe_has_rounded_bottom_corners_and_running_keeps_neutral_fill()
-> gpui::Result<()> {
    use axlauncher_ui::{AppContext, Palette, WindowOptions, kit};
    let app = TestAppContext::single();
    let (handle, _) = axlauncher_ui::test_window!(&app, |cx| {
        kit::init(cx);
        cx.set_reduce_motion(true);
        kit::open_window(WindowOptions::default(), cx, |_, cx| cx.new(|_| Stripes))
    })?;
    let mut test = gpui::VisualTestContext::from_window(handle, &app);
    for palette in [Palette::Dark, Palette::Light] {
        test.update(|window, cx| {
            palette.install(cx);
            window.refresh();
            window.draw(cx).clear(cx);
            check_stripes(window, cx);
        });
    }
    app.quit();
    Ok(())
}

fn check_stripes(window: &gpui::Window, cx: &gpui::App) {
    let card = axlauncher_ui::SurfaceLevels::current(cx).card;
    let scale = window.scale_factor();
    let mut fills = window
        .painted_quads()
        .into_iter()
        .filter(|q| {
            q.bounds.size.height.as_f32() == f32::from(super::STAGE_HEIGHT) * scale
                && q.content_mask.bounds.contains(&q.bounds.origin)
        })
        .collect::<Vec<_>>();
    fills.sort_by_key(|q| q.bounds.origin.y.as_f32() as i32);
    assert_eq!(fills.len(), 2);
    for fill in &fills {
        let stripe = fill.background.as_solid().unwrap();
        assert!((stripe.l - card.l).abs() > 0.04);
        assert_eq!(stripe, fills[0].background.as_solid().unwrap());
        assert_eq!(fill.corner_radii.top_left.as_f32(), 0.);
    }
    assert_eq!(fills[0].corner_radii.bottom_left.as_f32(), 0.);
    assert_eq!(
        fills[1].corner_radii.bottom_left.as_f32(),
        f32::from(super::INNER_RADIUS) * scale
    );
}
