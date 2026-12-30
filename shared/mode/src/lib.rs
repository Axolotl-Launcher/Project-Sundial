// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU8, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    #[default]
    Performance,
    Balanced,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MotionPreference {
    #[default]
    System,
    Reduced,
    Standard,
}

impl MotionPreference {
    pub const fn follows_system(self) -> bool {
        matches!(self, Self::System)
    }

    pub const fn resolve(self, system_reduced: bool) -> bool {
        match self {
            Self::System => system_reduced,
            Self::Reduced => true,
            Self::Standard => false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MotionBehavior {
    Reduced,
    Standard,
}

impl MotionBehavior {
    pub const fn is_reduced(self) -> bool {
        matches!(self, Self::Reduced)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ModeCapabilities {
    mode: Mode,
}

impl ModeCapabilities {
    const fn new(mode: Mode) -> Self {
        Self { mode }
    }

    pub const fn motion_forced_reduced(self) -> bool {
        matches!(self.mode, Mode::Performance)
    }

    pub const fn motion_behavior(
        self,
        preference: MotionPreference,
        system_reduced: bool,
    ) -> MotionBehavior {
        if self.motion_forced_reduced() || preference.resolve(system_reduced) {
            MotionBehavior::Reduced
        } else {
            MotionBehavior::Standard
        }
    }

    pub const fn allows_full_motion(self) -> bool {
        matches!(self.mode, Mode::Balanced)
    }

    pub const fn allows_long_timers(self) -> bool {
        matches!(self.mode, Mode::Balanced)
    }

    pub const fn allows_expensive_effects(self) -> bool {
        matches!(self.mode, Mode::Balanced)
    }

    pub const fn simplified_ui(self) -> bool {
        !matches!(self.mode, Mode::Balanced)
    }

    pub const fn prefetch_enabled(self) -> bool {
        matches!(self.mode, Mode::Balanced)
    }

    pub fn choose<T>(self, balanced: T, performance: T) -> T {
        if matches!(self.mode, Mode::Balanced) {
            balanced
        } else {
            performance
        }
    }

    pub fn polling_interval(self, balanced: Duration, performance: Duration) -> Duration {
        self.choose(balanced, performance)
    }

    pub fn cache_capacity(self, balanced: usize, performance: usize) -> usize {
        self.choose(balanced, performance)
    }

    pub fn prefetch_budget(self, balanced: usize, performance: usize) -> usize {
        self.choose(balanced, performance)
    }

    pub fn decode_samples(self, balanced: usize, performance: usize) -> usize {
        self.choose(balanced, performance)
    }

    pub fn background_workers(self, balanced: usize, performance: usize) -> usize {
        self.choose(balanced, performance)
    }
}

type Listener = Arc<dyn Fn(ModeCapabilities) + Send + Sync>;

struct ModeState {
    mode: AtomicU8,
    next_subscriber: AtomicU64,
    subscribers: Mutex<BTreeMap<u64, Listener>>,
}

impl ModeState {
    fn mode(&self) -> Mode {
        match self.mode.load(Ordering::Acquire) {
            1 => Mode::Balanced,
            _ => Mode::Performance,
        }
    }

    fn encode(mode: Mode) -> u8 {
        match mode {
            Mode::Performance => 0,
            Mode::Balanced => 1,
        }
    }
}

#[derive(Clone)]
pub struct ModeSource {
    state: Arc<ModeState>,
}

impl Default for ModeSource {
    fn default() -> Self {
        Self::new(Mode::Performance)
    }
}

impl ModeSource {
    pub fn new(mode: Mode) -> Self {
        Self {
            state: Arc::new(ModeState {
                mode: AtomicU8::new(ModeState::encode(mode)),
                next_subscriber: AtomicU64::new(1),
                subscribers: Mutex::new(BTreeMap::new()),
            }),
        }
    }

    pub fn api(&self) -> ModeApi {
        ModeApi {
            state: Arc::clone(&self.state),
        }
    }

    pub fn set_mode(&self, mode: Mode) -> bool {
        let previous = self
            .state
            .mode
            .swap(ModeState::encode(mode), Ordering::AcqRel);
        if previous == ModeState::encode(mode) {
            return false;
        }
        let capabilities = ModeCapabilities::new(mode);
        let listeners = self
            .state
            .subscribers
            .lock()
            .map(|subscribers| subscribers.values().cloned().collect::<Vec<_>>())
            .unwrap_or_default();
        for listener in listeners {
            listener(capabilities);
        }
        true
    }

    pub fn subscribe(
        &self,
        listener: impl Fn(ModeCapabilities) + Send + Sync + 'static,
    ) -> ModeSubscription {
        self.api().subscribe(listener)
    }
}

#[derive(Clone)]
pub struct ModeApi {
    state: Arc<ModeState>,
}

impl ModeApi {
    pub fn capabilities(&self) -> ModeCapabilities {
        ModeCapabilities::new(self.state.mode())
    }

    pub fn motion_behavior(
        &self,
        preference: MotionPreference,
        system_reduced: bool,
    ) -> MotionBehavior {
        self.capabilities()
            .motion_behavior(preference, system_reduced)
    }

    pub fn subscribe(
        &self,
        listener: impl Fn(ModeCapabilities) + Send + Sync + 'static,
    ) -> ModeSubscription {
        let id = self.state.next_subscriber.fetch_add(1, Ordering::Relaxed);
        if let Ok(mut subscribers) = self.state.subscribers.lock() {
            subscribers.insert(id, Arc::new(listener));
        }
        ModeSubscription {
            state: Arc::downgrade(&self.state),
            id,
        }
    }
}

pub struct ModeSubscription {
    state: Weak<ModeState>,
    id: u64,
}

impl Drop for ModeSubscription {
    fn drop(&mut self) {
        if let Some(state) = self.state.upgrade() {
            if let Ok(mut subscribers) = state.subscribers.lock() {
                subscribers.remove(&self.id);
            }
        }
    }
}

#[cfg(test)]
#[path = "../../../tests/shared/mode/src/lib.rs"]
mod tests;
