// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use sysinfo::{MemoryRefreshKind, RefreshKind, System};

pub struct PhysicalMemory {
    available_bytes: u64,
    total_bytes: u64,
}

#[cfg(test)]
#[path = "../../../../tests/backend/owners/storage/src/memory.rs"]
mod tests;

impl PhysicalMemory {
    const UNAVAILABLE: Self = Self {
        available_bytes: 0,
        total_bytes: 0,
    };

    pub fn read() -> Self {
        let refresh = RefreshKind::nothing().with_memory(MemoryRefreshKind::nothing().with_ram());
        Self::from_system(System::new_with_specifics(refresh))
    }

    fn from_system(system: Result<System, sysinfo::Error>) -> Self {
        let Ok(system) = system else {
            return Self::UNAVAILABLE;
        };
        Self::from_reading(system.available_memory(), system.total_memory())
    }

    fn from_reading(available_bytes: u64, total_bytes: u64) -> Self {
        if total_bytes == 0 || available_bytes > total_bytes {
            return Self::UNAVAILABLE;
        }
        Self {
            available_bytes,
            total_bytes,
        }
    }

    pub fn available_bytes(&self) -> u64 {
        self.available_bytes
    }

    pub fn total_bytes(&self) -> u64 {
        self.total_bytes
    }
}
