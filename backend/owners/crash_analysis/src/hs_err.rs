// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

#[derive(Debug, Clone, Default)]
pub struct JvmFatalError {
    pub problematic_frame: Option<String>,
    pub siginfo: Option<String>,
    pub java_version: Option<String>,
    pub command_line: Option<String>,
}

impl JvmFatalError {
    // no-trace: pure JVM crash text parser inside launch analysis.
    pub(crate) fn frame(text: &str) -> Option<(usize, &str)> {
        let mut lines = text.lines().enumerate();
        lines
            .by_ref()
            .find(|(_, line)| line.contains("Problematic frame:"))?;
        lines.next().map(|(index, line)| (index + 1, line))
    }

    // no-trace: pure JVM crash text parser inside launch analysis.
    pub fn parse(text: &str) -> Self {
        Self {
            problematic_frame: Self::frame(text).map(|(_, line)| line.chars().take(1000).collect()),
            siginfo: field(text, "siginfo:", 1000),
            java_version: field(text, "JRE version:", 1000),
            command_line: field(text, "Command Line:", 4000),
        }
    }
}

fn field(text: &str, label: &str, limit: usize) -> Option<String> {
    text.lines().find_map(|line| {
        let value = line.trim_start_matches('#').trim().strip_prefix(label)?;
        Some(value.trim().chars().take(limit).collect())
    })
}
