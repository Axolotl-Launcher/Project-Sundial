// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

#[derive(Debug, Clone)]
pub struct LogEvent {
    pub level: String,
    pub thread: String,
    pub logger: Option<String>,
    pub message: String,
    pub line: usize,
}

impl LogEvent {
    // no-trace: pure log event parser inside launch analysis.
    pub fn parse(text: &str) -> Vec<Self> {
        matching(text, |_| true).collect()
    }

    // no-trace: pure log event parser inside launch analysis.
    pub(crate) fn errors(text: &str) -> impl Iterator<Item = Self> {
        matching(text, |level| matches!(level, "ERROR" | "FATAL"))
    }
}

fn matching(text: &str, include: fn(&str) -> bool) -> impl Iterator<Item = LogEvent> {
    let mut lines = text.lines().enumerate().peekable();
    std::iter::from_fn(move || {
        let (line, (thread, level, logger, message)) = lines.find_map(|(line, text)| {
            let header = fields(text)?;
            include(header.1).then_some((line, header))
        })?;
        let mut message: String = message.chars().take(64 * 1024).collect();
        while message.len() < 64 * 1024
            && let Some((_, continuation)) = lines.next_if(|(_, text)| fields(text).is_none())
        {
            message.push('\n');
            message.extend(continuation.chars().take(4000));
        }
        Some(LogEvent {
            level: level.to_owned(),
            thread: thread.to_owned(),
            logger: logger.map(str::to_owned),
            message,
            line: line + 1,
        })
    })
}

fn fields(text: &str) -> Option<(&str, &str, Option<&str>, &str)> {
    let (_, text) = text.strip_prefix('[')?.split_once("] [")?;
    let (header, text) = text.split_once(']')?;
    let (thread, level) = header.rsplit_once('/')?;
    if let Some(message) = text.strip_prefix(": ") {
        return Some((thread, level, None, message));
    }
    if let Some(text) = text.strip_prefix(" [") {
        let (logger, message) = text.split_once("]: ")?;
        let logger = logger.split_once('/').map_or(logger, |(name, _)| name);
        return Some((thread, level, Some(logger), message));
    }
    let (logger, message) = text.strip_prefix(" (")?.split_once("): ")?;
    Some((thread, level, Some(logger), message))
}
