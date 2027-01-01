// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::cell::Cell;

use axlauncher_mode::{Mode, ModeCapabilities, ModeSource, MotionBehavior, MotionPreference};
use gpui_kit::base::{ReduceMotionPreference, set_reduce_motion_preference};

use crate::{App, Global};

struct ModeRuntime {
    source: ModeSource,
    preference: MotionPreference,
    system_reduced: Cell<bool>,
}

impl Global for ModeRuntime {}

pub fn install_mode_runtime(cx: &mut App, source: ModeSource, preference: MotionPreference) {
    let system_reduced = cx.reduce_motion();
    cx.set_global(ModeRuntime {
        source,
        preference,
        system_reduced: Cell::new(system_reduced),
    });
    apply_motion_runtime(cx);
}

fn capture_system_reading(cx: &App) {
    let Some(runtime) = cx.try_global::<ModeRuntime>() else {
        return;
    };
    if runtime.preference.follows_system()
        && !runtime.source.api().capabilities().motion_forced_reduced()
    {
        runtime.system_reduced.set(cx.reduce_motion());
    }
}

fn apply_motion_runtime(cx: &mut App) {
    let Some(runtime) = cx.try_global::<ModeRuntime>() else {
        return;
    };
    let capabilities = runtime.source.api().capabilities();
    let preference = runtime.preference;
    let system_reduced = runtime.system_reduced.get();
    if capabilities.motion_forced_reduced() {
        set_reduce_motion_preference(ReduceMotionPreference::Reduce, cx);
        return;
    }
    match preference {
        MotionPreference::Reduced => {
            set_reduce_motion_preference(ReduceMotionPreference::Reduce, cx);
        }
        MotionPreference::Standard => {
            set_reduce_motion_preference(ReduceMotionPreference::Allow, cx);
        }
        MotionPreference::System => {
            let before = cx.reduce_motion();
            set_reduce_motion_preference(ReduceMotionPreference::System, cx);
            let after = cx.reduce_motion();
            let desired = if after != before {
                after
            } else {
                system_reduced
            };
            if let Some(runtime) = cx.try_global::<ModeRuntime>() {
                runtime.system_reduced.set(desired);
            }
            if after != desired {
                cx.set_reduce_motion(desired);
            }
        }
    }
}

pub fn set_mode(cx: &mut App, mode: Mode) -> bool {
    capture_system_reading(cx);
    let Some(runtime) = cx.try_global::<ModeRuntime>() else {
        return false;
    };
    let source = runtime.source.clone();
    let changed = source.set_mode(mode);
    if changed {
        apply_motion_runtime(cx);
        cx.refresh_windows();
    }
    changed
}

pub fn set_motion_preference(cx: &mut App, preference: MotionPreference) {
    capture_system_reading(cx);
    let Some(runtime) = cx.try_global::<ModeRuntime>() else {
        return;
    };
    let source = runtime.source.clone();
    let system_reduced = runtime.system_reduced.get();
    cx.set_global(ModeRuntime {
        source,
        preference,
        system_reduced: Cell::new(system_reduced),
    });
    apply_motion_runtime(cx);
    cx.refresh_windows();
}

pub fn mode_capabilities(cx: &App) -> Option<ModeCapabilities> {
    cx.try_global::<ModeRuntime>()
        .map(|runtime| runtime.source.api().capabilities())
}

pub fn motion_preference(cx: &App) -> MotionPreference {
    cx.try_global::<ModeRuntime>()
        .map_or(MotionPreference::System, |runtime| runtime.preference)
}

pub fn motion_behavior(cx: &App) -> MotionBehavior {
    let Some(runtime) = cx.try_global::<ModeRuntime>() else {
        return if cx.reduce_motion() {
            MotionBehavior::Reduced
        } else {
            MotionBehavior::Standard
        };
    };
    let capabilities = runtime.source.api().capabilities();
    let system_reduced = if capabilities.motion_forced_reduced() {
        runtime.system_reduced.get()
    } else if runtime.preference.follows_system() {
        let system_reduced = cx.reduce_motion();
        runtime.system_reduced.set(system_reduced);
        system_reduced
    } else {
        runtime.system_reduced.get()
    };
    capabilities.motion_behavior(runtime.preference, system_reduced)
}

pub fn reduced_motion(cx: &App) -> bool {
    motion_behavior(cx).is_reduced()
}

pub fn mode_forces_reduced_motion(cx: &App) -> bool {
    mode_capabilities(cx).is_some_and(|capabilities| capabilities.motion_forced_reduced())
}

pub fn animation_enabled(cx: &App) -> bool {
    !reduced_motion(cx)
}

pub fn long_timers_enabled(cx: &App) -> bool {
    !reduced_motion(cx)
        && mode_capabilities(cx).is_none_or(|capabilities| capabilities.allows_long_timers())
}

pub fn expensive_effects_enabled(cx: &App) -> bool {
    !reduced_motion(cx)
        && mode_capabilities(cx).is_none_or(|capabilities| capabilities.allows_expensive_effects())
}
