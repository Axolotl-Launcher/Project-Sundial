// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! One bounded dispatcher per desktop lifecycle.

use axlauncher_network::DnsResolution;
use axlauncher_spi::Cancellation;
use axlauncher_storage::DataDir;
use std::{
    collections::HashMap,
    path::Path,
    sync::{Arc, Mutex},
    thread::{self, JoinHandle},
    time::Duration,
};
use tokio::{
    sync::mpsc,
    task::{JoinSet, LocalSet},
};

use crate::{
    dispatch::Session,
    model::Action,
    response::{Responder, STOPPED},
};

const LIMIT: usize = 16;
const RUNTIME_STOP_TIMEOUT: Duration = Duration::from_secs(2);

#[derive(Clone, Default)]
pub struct AccountRuntime(Arc<Mutex<State>>);

#[derive(Default)]
enum State {
    #[default]
    Idle,
    Running {
        sender: mpsc::Sender<Request>,
        thread: JoinHandle<()>,
        stop: Cancellation,
    },
    Closed,
}

pub(crate) struct Request {
    pub data: DataDir,
    pub dns: DnsResolution,
    pub action: Action,
    pub cancel: Cancellation,
    pub reply: Responder,
}

impl AccountRuntime {
    pub(crate) fn submit(&self, request: Request) -> Result<(), String> {
        let mut state = self.0.lock().map_err(|_| STOPPED)?;
        if matches!(&*state, State::Idle)
            || matches!(&*state,State::Running{thread,..} if thread.is_finished())
        {
            let (sender, receiver) = mpsc::channel(LIMIT);
            let stop = Cancellation::default();
            let signal = stop.clone();
            let thread = thread::Builder::new()
                .name("accounts".into())
                .spawn(move || thread_main(receiver, signal))
                .map_err(|error| format!("Could not start account service: {error}"))?;
            *state = State::Running {
                sender,
                thread,
                stop,
            };
        }
        let State::Running { sender, .. } = &*state else {
            return Err("Launcher is closing.".into());
        };
        sender.try_send(request).map_err(|error| match error {
            mpsc::error::TrySendError::Full(_) => "Account service is busy. Try again.".into(),
            mpsc::error::TrySendError::Closed(_) => STOPPED.into(),
        })
    }

    pub fn shutdown(&self) -> Option<JoinHandle<()>> {
        let mut state = self.0.lock().unwrap_or_else(|error| error.into_inner());
        if let State::Running { thread, stop, .. } = std::mem::replace(&mut *state, State::Closed) {
            stop.cancel();
            Some(thread)
        } else {
            None
        }
    }
}

fn thread_main(receiver: mpsc::Receiver<Request>, signal: Cancellation) {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .max_blocking_threads(8)
        .build();
    match runtime {
        Ok(runtime) => {
            LocalSet::new().block_on(&runtime, run(receiver, signal));
            runtime.shutdown_timeout(RUNTIME_STOP_TIMEOUT);
        }
        Err(error) => eprintln!("Unable to start account service: {error}"),
    }
}
async fn run(mut receiver: mpsc::Receiver<Request>, stop: Cancellation) {
    let mut sessions = HashMap::new();
    let mut tasks = JoinSet::new();
    loop {
        tokio::select! {
            biased;
            ()=stop.cancelled()=>break,
            Some(result)=tasks.join_next(),if !tasks.is_empty()=>if result.is_err(){sessions.clear();},
            next=receiver.recv(),if tasks.len()<LIMIT=>{
                let Some(request)=next else{break};
                let root=request.data.account_home().map(Path::to_owned);
                let accounts=sessions.entry(root).or_insert_with(Session::default).clone();
                tasks.spawn_local(execute(accounts,request,stop.clone()));
            }
        }
    }
    stop.cancel();
    drop(receiver);
    let deadline = tokio::time::Instant::now() + RUNTIME_STOP_TIMEOUT;
    while !tasks.is_empty() {
        match tokio::time::timeout_at(deadline, tasks.join_next()).await {
            Ok(Some(_)) => {}
            Ok(None) => break,
            Err(_) => {
                tracing::warn!(
                    timeout = ?RUNTIME_STOP_TIMEOUT,
                    "account tasks did not stop within the shutdown budget"
                );
                tasks.abort_all();
                break;
            }
        }
    }
}

async fn execute(accounts: Session, request: Request, stop: Cancellation) {
    let Request {
        data,
        dns,
        action,
        cancel,
        reply,
    } = request;
    let reply = Arc::new(reply);
    let work = accounts.handle(data, dns, action, Arc::clone(&reply), cancel.clone());
    tokio::pin!(work);
    let result = tokio::select! {
        biased;
        ()=stop.cancelled()=>{cancel.cancel();work.await}
        result=&mut work=>result,
    };
    if let Err(message) = result {
        reply.fail(message);
    }
}

#[cfg(test)]
#[path = "../../../../../tests/backend/owners/minecraft/accounts/src/runtime.rs"]
mod tests;
