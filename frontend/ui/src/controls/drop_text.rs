// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use crate::Window;
use std::sync::OnceLock;

pub type DropRead = Box<dyn FnOnce() -> Option<String> + Send>;
type DropReader = fn(&Window) -> Option<DropRead>;

static READER: OnceLock<DropReader> = OnceLock::new();

pub fn install_drop_reader(reader: DropReader) {
    READER.get_or_init(|| reader);
}

pub fn drop_reader(window: &Window) -> Option<DropRead> {
    READER.get()?(window)
}
