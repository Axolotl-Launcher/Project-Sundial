// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_event::{EventId, EventOrigin, EventPayload, EventScope, Reservation, ReserveError};

use super::{DesktopEvents, publish_reserved};

pub struct RequestCompletion<E> {
    slot: Reservation,
    settled: E,
}

impl<E: EventPayload> RequestCompletion<E> {
    pub(in crate::desktop) fn reserve(
        events: &DesktopEvents,
        settled: E,
    ) -> Result<Self, ReserveError> {
        Ok(Self {
            slot: events.try_reserve(EventScope::System)?,
            settled,
        })
    }

    pub fn id(&self) -> EventId {
        self.slot.id()
    }

    pub async fn run<T>(self, request: impl Future<Output = T>) -> T {
        let result = request.await;
        let notice = self.slot.envelope(EventOrigin::System, self.settled, None);
        publish_reserved(self.slot, notice);
        result
    }
}
