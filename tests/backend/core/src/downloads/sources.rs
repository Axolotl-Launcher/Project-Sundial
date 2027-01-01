// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

fn sample(name: SourceName, gate: Gate, degraded: bool) -> HostSample {
    HostSample {
        name,
        gate,
        degraded,
        latency: Some(Duration::from_millis(84)),
        bytes_per_second: Some(123456),
    }
}

#[test]
fn latest_sample_per_service_preserves_the_circuit_state_and_measurements() {
    let rows = project(vec![
        sample(SourceName::Mcim, Gate::Probe, true),
        sample(
            SourceName::CurseForge,
            Gate::Open(Duration::from_secs(4)),
            true,
        ),
        sample(SourceName::CurseForge, Gate::Ready, false),
        sample(SourceName::Bmclapi, Gate::Ready, true),
        sample(SourceName::Other, Gate::Ready, false),
    ]);
    assert_eq!(
        rows.iter().map(|r| (r.name, r.state)).collect::<Vec<_>>(),
        [
            (SourceName::CurseForge, SourceState::Open),
            (SourceName::Bmclapi, SourceState::Degraded),
            (SourceName::Mcim, SourceState::Probe),
            (SourceName::Other, SourceState::Ready),
        ]
    );
    assert_eq!(rows[0].latency, Some(Duration::from_millis(84)));
    assert_eq!(rows[0].bytes_per_second, Some(123456));
}
