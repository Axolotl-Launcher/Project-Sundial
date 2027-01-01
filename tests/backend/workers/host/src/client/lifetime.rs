// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::client::{Output, Pending, Request, protocol};
use axlauncher_observability::TraceContext;
use std::sync::mpsc;
use tokio::sync::mpsc::unbounded_channel;

fn active(started: Instant) -> (State<u8>, Request<u8>, mpsc::Receiver<WriteFrame>) {
    let (writer, outgoing) = mpsc::channel();
    let (sender, receiver) = unbounded_channel();
    let trace = Some(TraceContext::root());
    let state = State {
        requests: [(
            1,
            Pending {
                started,
                sender,
                trace,
            },
        )]
        .into(),
        next_id: 2,
        leases: 1,
        status: None,
        stopping: None,
    };
    let request = Request {
        receiver,
        writer,
        id: 1,
        finished: false,
        trace,
    };
    (state, request, outgoing)
}

#[test]
fn dropping_an_in_flight_request_cancels_once_and_late_completion_releases_the_slot() {
    let started = Instant::now();
    let (mut state, request, outgoing) = active(started);
    let trace = request.trace();
    drop(request);
    let WriteFrame::Data(frame) = outgoing.try_recv().unwrap() else {
        panic!("expected cancel")
    };
    assert!(matches!(
        protocol::read::<protocol::Input<()>>(&mut frame.as_slice()).unwrap(),
        Some(protocol::Input::Cancel { id: 1 })
    ));
    assert!(outgoing.try_recv().is_err());
    assert!(!state.request_expired(started));
    assert!(state.request_expired(started + REQUEST_TIMEOUT));
    state
        .deliver(Output::Event {
            id: 1,
            reply: 5,
            trace,
        })
        .unwrap();
    state
        .deliver(Output::Finished {
            id: 1,
            result: Ok(()),
            trace,
        })
        .unwrap();
    assert!(state.requests.is_empty());
    assert!(!state.request_expired(started + REQUEST_TIMEOUT));
}

#[test]
fn a_missing_or_unrelated_reply_trace_cannot_complete_an_active_operation() {
    let (mut state, mut request, _outgoing) = active(Instant::now());
    for trace in [None, Some(TraceContext::root())] {
        assert!(
            state
                .deliver(Output::Event {
                    id: 1,
                    reply: 2,
                    trace
                })
                .is_none()
        );
        assert!(
            state
                .deliver(Output::Finished {
                    id: 1,
                    result: Ok(()),
                    trace
                })
                .is_none()
        );
    }
    assert_eq!(state.requests.len(), 1);
    assert!(request.receiver.try_recv().is_err());
}
