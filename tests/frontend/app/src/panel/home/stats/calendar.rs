// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use gpui::VisualTestContext;

pub(in crate::panel::home) fn seed_calendar(
    data: &axlauncher_storage::DataDir,
) -> jiff::civil::Date {
    use axlauncher_state::profile::{self, Game};
    let day = jiff::civil::date(2025, 11, 12);
    let noon = day
        .at(12, 0, 0, 0)
        .to_zoned_datetime(jiff::tz::TimeZone::system())
        .unwrap()
        .timestamp()
        .as_second() as u64;
    for (name, seconds, end) in [
        ("Short", 120, noon + 3600),
        ("Long", 900, noon),
        ("Idle", 0, noon),
    ] {
        let dir = profile::create(
            data.path(axlauncher_storage::DataPath::Profiles),
            name,
            Game::new("1.21.1"),
        )
        .unwrap();
        let id = dir.file_name().unwrap().to_str().unwrap();
        if seconds > 0 {
            profile::record_playtime(&dir, id, end, seconds, None).unwrap();
        }
    }
    day
}

pub(in crate::panel::home) fn check_calendar(
    test: &mut VisualTestContext,
    view: &axlauncher_ui::Entity<RootView>,
) {
    view.read_with(test, |root, _| {
        let day = root.home.widgets.calendar_day.unwrap();
        let played = root.home.stats.played_on(day, root.instances.entries());
        assert_eq!(
            played
                .iter()
                .map(|(i, s)| (i.name(), *s))
                .collect::<Vec<_>>(),
            [("Short", 120), ("Long", 900)]
        );
    });
    let calendar = test.debug_bounds("home-calendar-card").unwrap();
    let insights = test.debug_bounds("home-insights-card").unwrap();
    assert_eq!(calendar.bottom(), insights.bottom());
    assert_eq!(calendar.size.height, px(330.));
    for (a, b) in [
        ("home-calendar-day-1", "home-calendar-day-8"),
        ("home-calendar-day-23", "home-calendar-day-30"),
    ] {
        let first = test.debug_bounds(a).unwrap();
        let next = test.debug_bounds(b).unwrap();
        assert_eq!(first.left(), next.left());
        assert_eq!(first.right(), next.right());
    }
    let browse = test.debug_bounds("calendar-browse-day").unwrap();
    test.simulate_click(browse.center(), gpui::Modifiers::default());
    test.run_until_parked();
    test.update(|w, cx| w.draw(cx).clear(cx));
    assert!(test.debug_bounds("calendar-day-rows").unwrap().size.height >= px(68.));
    test.update(|w, cx| {
        use axlauncher_ui::WindowExt;
        w.close_dialog(cx);
    });
    test.run_until_parked();
    let first = test.debug_bounds("home-calendar-day-1").unwrap();
    test.simulate_click(first.center(), gpui::Modifiers::default());
    test.run_until_parked();
    test.update(|w, cx| w.draw(cx).clear(cx));
    assert!(test.debug_bounds("calendar-no-play").is_some());
    view.read_with(test, |v, _| {
        assert_eq!(v.home.widgets.calendar_day.unwrap().day(), 1);
    });
}
