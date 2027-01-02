// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::collections::VecDeque;
use std::pin::Pin;
use std::task::{Context as TaskContext, Poll};
use std::time::Duration;

use axlauncher_network_spi::auth::{ByteStream, TransportError};
use futures::stream::{self, Stream, StreamExt};

use crate::AiClientError;
use crate::error::redact_error;
use crate::protocol::StreamParser;
use crate::sse::{SseDecoder, SseEvent};
use crate::types::StreamEvent;

const STREAM_IDLE_TIMEOUT: Duration = Duration::from_secs(120);
const MAX_SSE_EVENT_BYTES: usize = 4 * 1024 * 1024;

pub struct ChatStream {
    inner: Pin<Box<dyn Stream<Item = Result<StreamEvent, AiClientError>> + Send>>,
}

impl ChatStream {
    fn new<S>(stream: S) -> Self
    where
        S: Stream<Item = Result<StreamEvent, AiClientError>> + Send + 'static,
    {
        Self {
            inner: Box::pin(stream),
        }
    }
}

impl Stream for ChatStream {
    type Item = Result<StreamEvent, AiClientError>;

    fn poll_next(mut self: Pin<&mut Self>, cx: &mut TaskContext<'_>) -> Poll<Option<Self::Item>> {
        self.inner.as_mut().poll_next(cx)
    }
}

enum Step {
    Event(StreamEvent),
    Pending,
    Finished,
}

struct EventStreamState {
    chunks: ByteStream,
    decoder: SseDecoder,
    parser: Box<dyn StreamParser + Send>,
    pending: VecDeque<StreamEvent>,
    complete: bool,
    redaction: Option<String>,
}

impl EventStreamState {
    fn take_pending(&mut self) -> Option<StreamEvent> {
        let event = self.pending.pop_front()?;
        if matches!(event, StreamEvent::Done) {
            self.complete = true;
        }
        Some(event)
    }

    fn pending_step(&mut self) -> Step {
        match self.take_pending() {
            Some(event) => Step::Event(event),
            None if self.complete => Step::Finished,
            None => Step::Pending,
        }
    }

    async fn next_event(&mut self) -> Result<Step, AiClientError> {
        if let Some(event) = self.take_pending() {
            return Ok(Step::Event(event));
        }
        if self.complete {
            return Ok(Step::Finished);
        }
        let next = tokio::time::timeout(STREAM_IDLE_TIMEOUT, self.chunks.next()).await;
        match next {
            Err(_) => return Err(AiClientError::Transport(TransportError::Timeout)),
            Ok(Some(Err(error))) => return Err(AiClientError::from(error)),
            Ok(Some(Ok(chunk))) => self.push_chunk(&chunk)?,
            Ok(None) => self.finish_stream()?,
        }
        Ok(self.pending_step())
    }

    fn push_chunk(&mut self, chunk: &[u8]) -> Result<(), AiClientError> {
        let events = self
            .decoder
            .push(chunk)
            .map_err(|error| redact_error(error, self.redaction.as_deref()))?;
        self.push_sse_events(events)
    }

    fn finish_stream(&mut self) -> Result<(), AiClientError> {
        let events = self
            .decoder
            .finish()
            .map_err(|error| redact_error(error, self.redaction.as_deref()))?;
        self.push_sse_events(events)?;
        let final_events = self
            .parser
            .finish()
            .map_err(|error| redact_error(error, self.redaction.as_deref()))?;
        push_parser_events(self, final_events);
        if self.pending.is_empty() {
            self.complete = true;
        }
        Ok(())
    }

    fn push_sse_events(&mut self, events: Vec<SseEvent>) -> Result<(), AiClientError> {
        events
            .into_iter()
            .try_for_each(|event| self.push_sse_event(event))
    }

    fn push_sse_event(&mut self, event: SseEvent) -> Result<(), AiClientError> {
        let parsed = self
            .parser
            .event(event)
            .map_err(|error| redact_error(error, self.redaction.as_deref()))?;
        push_parser_events(self, parsed);
        Ok(())
    }
}

// no-trace: builds a lazy event stream; request tracing belongs to the transport.
pub(crate) fn chat_stream(
    chunks: ByteStream,
    parser: Box<dyn StreamParser + Send>,
    redaction: Option<String>,
) -> ChatStream {
    let state = EventStreamState {
        chunks,
        decoder: SseDecoder::new(MAX_SSE_EVENT_BYTES),
        parser,
        pending: VecDeque::new(),
        complete: false,
        redaction,
    };
    ChatStream::new(stream::try_unfold(state, next_yield))
}

async fn next_yield(
    mut state: EventStreamState,
) -> Result<Option<(StreamEvent, EventStreamState)>, AiClientError> {
    loop {
        match state.next_event().await? {
            Step::Event(event) => return Ok(Some((event, state))),
            Step::Finished => return Ok(None),
            Step::Pending => {}
        }
    }
}

fn push_parser_events(state: &mut EventStreamState, events: Vec<StreamEvent>) {
    for event in events {
        let done = matches!(event, StreamEvent::Done);
        state.pending.push_back(event);
        if done {
            state.complete = true;
            break;
        }
    }
}
