// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use jiff::Timestamp;
use jiff::ZonedDateTime;
use jiff::tz::TimeZone;

pub trait Clock: Send + Sync {
    fn now(&self) -> ZonedDateTime;
}

#[derive(Debug, Clone)]
pub struct SystemClock {
    time_zone: TimeZone,
}

impl SystemClock {
    pub fn new() -> Self {
        Self {
            time_zone: time_zone_or_utc(TimeZone::try_system()),
        }
    }
}

impl Default for SystemClock {
    fn default() -> Self {
        Self::new()
    }
}

impl Clock for SystemClock {
    fn now(&self) -> ZonedDateTime {
        Timestamp::now().to_zoned_datetime(self.time_zone.clone())
    }
}

#[derive(Debug)]
pub struct ManualClock {
    current: Mutex<ZonedDateTime>,
}

impl ManualClock {
    pub fn new(at: ZonedDateTime) -> Self {
        Self {
            current: Mutex::new(at),
        }
    }

    pub fn set(&self, at: ZonedDateTime) {
        *self
            .current
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = at;
    }
}

impl Clock for ManualClock {
    fn now(&self) -> ZonedDateTime {
        self.current
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }
}

pub fn time_zone_or_utc(result: Result<TimeZone, jiff::Error>) -> TimeZone {
    match result {
        Ok(time_zone) => time_zone,
        Err(_) => {
            warn_missing_system_zone();
            TimeZone::UTC
        }
    }
}

fn warn_missing_system_zone() {
    static WARNED: AtomicBool = AtomicBool::new(false);
    if !WARNED.swap(true, Ordering::Relaxed) {
        eprintln!("axlauncher: system time zone unavailable; file logs use UTC");
    }
}
