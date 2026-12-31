// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn a_late_port_report_never_becomes_a_launch_notice() {
    let (send, receive) = std::sync::mpsc::channel();
    let (observe, started) = observer(tempfile::tempfile().unwrap(), Weak::new(), move |signal| {
        send.send(signal).unwrap()
    });
    observe(GameSignal::Spawned(42));
    observe(GameSignal::Ready);
    observe(GameSignal::WorldStarted);
    observe(GameSignal::LanPort(25565.try_into().unwrap()));
    drop(observe);
    assert!(started.get().is_some());
    assert_eq!(
        receive.into_iter().collect::<Vec<_>>(),
        [None, Some(GameSignal::Ready)]
    );
}
