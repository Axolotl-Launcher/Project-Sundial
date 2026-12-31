// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use gpui::TestAppContext;

impl Thumbnails {
    pub(in crate::panel::instances::library) fn frame(
        &self,
        index: usize,
    ) -> std::sync::Weak<RenderImage> {
        Arc::downgrade(self.ready[&index].as_ref().unwrap())
    }
}

#[test]
fn screenshot_cache_releases_evicted_frames_and_cancels_reads_on_close() {
    let app = TestAppContext::single();
    let owner = app.update(|cx| cx.new(Thumbnails::new));
    let cache = app.read(|cx| owner.read(cx).clone());
    let png = include_bytes!("../../../../../../../frontend/ui/assets/loaders/fabric.png");
    let load = |_| std::future::ready(Ok(png.to_vec()));
    app.update(|cx| cache.update(cx, |cache, cx| cache.prepare([0, 1].into(), load, cx)));
    app.run_until_parked();
    let frame = |index| app.read(|cx| cache.read(cx).frame(index));
    let evicted = frame(0);
    let visible = frame(1);
    let scroll =
        || app.update(|cx| cache.update(cx, |cache, cx| cache.prepare([1].into(), load, cx)));
    scroll();
    assert!(evicted.upgrade().is_some());
    scroll();
    assert!(evicted.upgrade().is_none());
    assert!(visible.upgrade().is_some());

    let (send, receive) = futures::channel::oneshot::channel::<Vec<u8>>();
    let receive = std::cell::RefCell::new(Some(receive));
    let delayed = |_| {
        let receiver = receive.take().unwrap();
        async move { Ok(receiver.await.unwrap()) }
    };
    app.update(|cx| cache.update(cx, |cache, cx| cache.prepare([1, 2].into(), delayed, cx)));
    app.run_until_parked();
    assert!(!send.is_canceled());
    app.update(|_| drop((cache, owner)));
    app.run_until_parked();
    assert!(send.is_canceled());
    assert!(visible.upgrade().is_none());
    app.quit();
}
