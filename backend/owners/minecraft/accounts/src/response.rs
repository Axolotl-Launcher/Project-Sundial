// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use crate::model::{AccountCommit, Reply};
use std::sync::Mutex;
use tokio::sync::mpsc;
pub type ObserveCommit = Box<dyn FnOnce(AccountCommit) + Send>;
pub(crate) const STOPPED: &str =
    "Account service stopped. Retry and sign in again for temporary accounts.";
pub(crate) struct Responder {
    sender: mpsc::Sender<Result<Reply, String>>,
    observe: Mutex<Option<ObserveCommit>>,
}

impl Responder {
    pub fn new(
        sender: mpsc::Sender<Result<Reply, String>>,
        observe: Option<ObserveCommit>,
    ) -> Self {
        Self {
            sender,
            observe: Mutex::new(observe),
        }
    }

    // no-trace: forwards a terminal status through the existing response channel
    pub fn fail(&self, message: String) {
        if let Err(error) = self.sender.try_send(Err(message)) {
            let reason = match error {
                mpsc::error::TrySendError::Full(_) => {
                    axlauncher_expected_discard::DiscardReason::QueueFull
                }
                mpsc::error::TrySendError::Closed(_) => {
                    axlauncher_expected_discard::DiscardReason::ReceiverGone
                }
            };
            axlauncher_expected_discard::discard_expected(Err::<(), _>(error), reason);
        }
    }
    fn committed(&self, commit: AccountCommit) -> Result<(), String> {
        if let Some(observe) = self.observe.lock().map_err(|_| STOPPED)?.take() {
            observe(commit);
        }
        Ok(())
    }
    pub fn send(&self, reply: Reply) -> Result<(), String> {
        if let Reply::Committed(commit) = reply {
            self.committed(commit)?;
            return Ok(());
        }
        self.sender
            .try_send(Ok(reply))
            .map_err(|_| "Account request closed.".into())
    }
}

pub(crate) async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
) -> Result<T, String> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|_| STOPPED.to_owned())
}
