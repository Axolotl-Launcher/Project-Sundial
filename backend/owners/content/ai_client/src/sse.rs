// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use crate::AiClientError;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SseEvent {
    pub event: Option<String>,
    pub data: String,
}

pub(crate) struct SseDecoder {
    line: Vec<u8>,
    event: Option<String>,
    data: String,
    pending_bytes: usize,
    max_event_bytes: usize,
    skip_lf: bool,
}

impl SseDecoder {
    // no-trace: pure in-memory AI encoding, decoding, parsing or dispatch; no I/O or span context.
    pub(crate) fn new(max_event_bytes: usize) -> Self {
        Self {
            line: Vec::new(),
            event: None,
            data: String::new(),
            pending_bytes: 0,
            max_event_bytes,
            skip_lf: false,
        }
    }

    // no-trace: pure in-memory AI encoding, decoding, parsing or dispatch; no I/O or span context.
    pub(crate) fn push(&mut self, chunk: &[u8]) -> Result<Vec<SseEvent>, AiClientError> {
        let mut events = Vec::new();
        for &byte in chunk {
            self.push_byte(byte, &mut events)?;
        }
        Ok(events)
    }

    fn push_byte(&mut self, byte: u8, events: &mut Vec<SseEvent>) -> Result<(), AiClientError> {
        if self.consume_crlf(byte) {
            return Ok(());
        }
        if byte == b'\r' || byte == b'\n' {
            self.skip_lf = byte == b'\r';
            let line = std::mem::take(&mut self.line);
            return self.process_line(line, events);
        }
        if self.line.len() + self.pending_bytes >= self.max_event_bytes {
            return Err(AiClientError::StreamEventTooLarge {
                limit: self.max_event_bytes,
            });
        }
        self.line.push(byte);
        Ok(())
    }

    fn consume_crlf(&mut self, byte: u8) -> bool {
        if !self.skip_lf {
            return false;
        }
        self.skip_lf = false;
        byte == b'\n'
    }

    // no-trace: pure in-memory AI encoding, decoding, parsing or dispatch; no I/O or span context.
    pub(crate) fn finish(&mut self) -> Result<Vec<SseEvent>, AiClientError> {
        let mut events = Vec::new();
        if !self.line.is_empty() {
            let line = std::mem::take(&mut self.line);
            self.process_line(line, &mut events)?;
        }
        self.dispatch(&mut events);
        Ok(events)
    }

    fn process_line(
        &mut self,
        line: Vec<u8>,
        events: &mut Vec<SseEvent>,
    ) -> Result<(), AiClientError> {
        if line.is_empty() {
            self.dispatch(events);
            return Ok(());
        }
        if line.starts_with(b":") {
            return Ok(());
        }
        let (field, value) = split_field(&line);
        let field = std::str::from_utf8(field)
            .map_err(|_| AiClientError::Decode("SSE field is not UTF-8".to_owned()))?;
        let value = std::str::from_utf8(value)
            .map_err(|_| AiClientError::Decode("SSE value is not UTF-8".to_owned()))?;
        let added = field.len() + value.len() + 1;
        if self.pending_bytes + added > self.max_event_bytes {
            return Err(AiClientError::StreamEventTooLarge {
                limit: self.max_event_bytes,
            });
        }
        match field {
            "event" => self.set_event(value, added),
            "data" => self.append_data(value, added),
            _ => {}
        }
        Ok(())
    }

    fn set_event(&mut self, value: &str, added: usize) {
        self.event = Some(value.to_owned());
        self.pending_bytes += added;
    }

    fn append_data(&mut self, value: &str, added: usize) {
        if !self.data.is_empty() {
            self.data.push('\n');
        }
        self.data.push_str(value);
        self.pending_bytes += added;
    }

    fn dispatch(&mut self, events: &mut Vec<SseEvent>) {
        let event = self.event.take();
        let data = std::mem::take(&mut self.data);
        self.pending_bytes = 0;
        if !data.is_empty() {
            events.push(SseEvent { event, data });
        }
    }
}

fn split_field(line: &[u8]) -> (&[u8], &[u8]) {
    let Some(position) = line.iter().position(|byte| *byte == b':') else {
        return (line, &[]);
    };
    let value = &line[position + 1..];
    (&line[..position], value.strip_prefix(b" ").unwrap_or(value))
}
