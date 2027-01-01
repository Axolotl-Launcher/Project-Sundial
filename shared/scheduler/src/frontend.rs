// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::future::Future;
use std::rc::Rc;

use futures::task::LocalSpawnExt;

pub type UiKey = &'static str;

#[derive(Clone)]
pub struct FrontendScheduler {
    shared: Rc<Frontend>,
}

struct Frontend {
    spawner: Box<dyn futures::task::LocalSpawn>,
    generation: Cell<u64>,
    next_token: Cell<u64>,
    latest: RefCell<HashMap<UiKey, u64>>,
}

impl FrontendScheduler {
    pub fn new(spawner: impl futures::task::LocalSpawn + 'static) -> Self {
        Self {
            shared: Rc::new(Frontend {
                spawner: Box::new(spawner),
                generation: Cell::new(0),
                next_token: Cell::new(0),
                latest: RefCell::new(HashMap::new()),
            }),
        }
    }

    pub fn submit<T: 'static>(
        &self,
        key: UiKey,
        reply: impl Future<Output = T> + 'static,
        render: impl FnOnce(T) + 'static,
    ) {
        let token = self.shared.next_token.get().wrapping_add(1);
        self.shared.next_token.set(token);
        self.shared.latest.borrow_mut().insert(key, token);
        let shared = Rc::downgrade(&self.shared);
        let spawned = self
            .shared
            .spawner
            .spawn_local(render_after_reply(shared, key, token, reply, render));
        if let Err(error) = spawned {
            tracing::warn!(%error, key, "frontend scheduler could not spawn the render");
        }
    }

    pub fn submit_reliable<T: 'static>(
        &self,
        key: UiKey,
        reply: impl Future<Output = T> + 'static,
        render: impl FnOnce(T) + 'static,
    ) {
        let generation = self.shared.generation.get();
        let shared = Rc::downgrade(&self.shared);
        let spawned = self
            .shared
            .spawner
            .spawn_local(render_reliable(shared, generation, key, reply, render));
        if let Err(error) = spawned {
            tracing::warn!(%error, key, "frontend scheduler could not spawn the reliable render");
        }
    }

    pub fn cancel_pending(&self) {
        self.shared
            .generation
            .set(self.shared.generation.get().wrapping_add(1));
        self.shared.latest.borrow_mut().clear();
    }
}

async fn render_after_reply<T>(
    shared: std::rc::Weak<Frontend>,
    key: UiKey,
    token: u64,
    reply: impl Future<Output = T>,
    render: impl FnOnce(T),
) {
    let result = reply.await;
    let Some(shared) = shared.upgrade() else {
        return;
    };
    render_if_latest(&shared, key, token, result, render);
}

async fn render_reliable<T>(
    shared: std::rc::Weak<Frontend>,
    generation: u64,
    _key: UiKey,
    reply: impl Future<Output = T>,
    render: impl FnOnce(T),
) {
    let result = reply.await;
    let Some(shared) = shared.upgrade() else {
        return;
    };
    if shared.generation.get() != generation {
        return;
    }
    render(result);
}

fn render_if_latest<T>(
    shared: &Frontend,
    key: UiKey,
    token: u64,
    result: T,
    render: impl FnOnce(T),
) {
    if shared.latest.borrow().get(&key) != Some(&token) {
        return;
    }
    shared.latest.borrow_mut().remove(&key);
    render(result);
}
