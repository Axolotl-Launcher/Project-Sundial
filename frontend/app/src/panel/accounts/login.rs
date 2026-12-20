// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Runs sign-in attempts off the GPUI thread and routes browser actions to it.

use std::sync::Arc;

use axlauncher_core::desktop::accounts::{
    AccountId, LauncherId, SignInCommit, SignInOutcome, SignInRequest, SignInStage,
};
use axlauncher_ui::{AsyncApp, Context, Task, WeakEntity};
use tokio::sync::mpsc;

use super::{AccountSnapshot, AccountsPanel, DesktopAccounts, SignInCancellation};

type LoginResult = Result<Option<AccountSnapshot>, String>;

pub(super) use axlauncher_core::desktop::accounts::Method;

pub(super) struct Attempt {
    pub(super) stage: Stage,
    pub(super) cancellation: SignInCancellation,
    pub(super) method: Method,
    launcher: LauncherId,
    expected: Option<AccountId>,
    /// The method to restart with once this attempt has been cancelled.
    restart: Option<Method>,
}

pub(super) enum Stage {
    Starting,
    Browser { url: String },
    Device { url: String, code: String },
}

impl AccountsPanel {
    pub(super) fn sign_in(
        &mut self,
        launcher: LauncherId,
        method: Method,
        expected: Option<AccountId>,
        cx: &mut Context<'_, Self>,
    ) {
        let Some(service) = self.service.clone() else {
            return;
        };
        if self.is_busy() {
            return;
        }
        let cancellation = SignInCancellation::default();
        let commit = cancellation.0.clone();
        let (sender, events) = mpsc::unbounded_channel();
        let worker = Arc::clone(&service);
        let request = SignInRequest::Microsoft {
            launcher,
            method,
            expected,
            proxy: self.proxy.clone(),
        };
        let Some(task) = self.run_account_task(
            async move { run(&worker, request, &sender, &commit).await },
            cx,
        ) else {
            return;
        };
        self.login = Some(Attempt {
            stage: Stage::Starting,
            cancellation,
            method,
            launcher,
            expected,
            restart: None,
        });
        self.error = None;
        cx.spawn(async move |view, cx| {
            Self::show_attempt(view, cx, service, events, task).await;
        })
        .detach();
        cx.notify();
    }

    fn show_sign_in(
        &mut self,
        service: &Arc<DesktopAccounts>,
        stage: Stage,
        cx: &mut Context<'_, Self>,
    ) {
        if !self.is_current(service) {
            return;
        }
        let Some(attempt) = &mut self.login else {
            return;
        };
        if attempt.cancellation.0.is_pending()
            && let Stage::Browser { url } = &stage
        {
            cx.open_url(url);
        }
        attempt.stage = stage;
        cx.notify();
    }

    fn finish_sign_in(
        &mut self,
        service: &Arc<DesktopAccounts>,
        result: LoginResult,
        cx: &mut Context<'_, Self>,
    ) {
        if !self.is_current(service) {
            return;
        }
        let finished = self.login.take();
        match result {
            Ok(snapshot) => {
                self.adding = self.adding && snapshot.is_none();
                let cancelled = snapshot.is_none();
                self.finish_account_change(snapshot, None, cx);
                self.restart_sign_in(finished.filter(|_| cancelled), cx);
            }
            Err(error) => self.finish_account_change(None, Some(error), cx),
        }
    }

    /// Starts the method the user switched to while `cancelled` was running.
    fn restart_sign_in(&mut self, cancelled: Option<Attempt>, cx: &mut Context<'_, Self>) {
        let Some(attempt) = cancelled else {
            return;
        };
        if let Some(method) = attempt.restart {
            self.sign_in(attempt.launcher, method, attempt.expected, cx);
        }
    }

    /// Cancels the running attempt and starts again with `method`.
    pub(super) fn switch_method(&mut self, method: Method, cx: &mut Context<'_, Self>) {
        let Some(attempt) = &mut self.login else {
            return;
        };
        if attempt.method == method || !attempt.cancellation.0.is_pending() {
            return;
        }
        attempt.method = method;
        attempt.stage = Stage::Starting;
        attempt.restart = Some(method);
        attempt.cancellation.0.cancel();
        cx.notify();
    }

    pub(super) fn cancel_sign_in(&mut self, cx: &mut Context<'_, Self>) {
        if let Some(attempt) = &mut self.login {
            attempt.restart = None;
            attempt.cancellation.0.cancel();
        }
        cx.notify();
    }
    async fn show_attempt(
        view: WeakEntity<Self>,
        cx: &mut AsyncApp,
        service: Arc<DesktopAccounts>,
        mut events: mpsc::UnboundedReceiver<Stage>,
        task: Task<LoginResult>,
    ) {
        while let Some(stage) = events.recv().await {
            let _ = view.update(cx, |view, cx| view.show_sign_in(&service, stage, cx));
        }
        let result = task.await;
        let _ = view.update(cx, |view, cx| view.finish_sign_in(&service, result, cx));
    }
}

async fn run(
    service: &DesktopAccounts,
    request: SignInRequest,
    sender: &mpsc::UnboundedSender<Stage>,
    commit: &SignInCommit,
) -> LoginResult {
    match service
        .sign_in(request, commit, |reply| match reply {
            SignInStage::Browser { url } => {
                let _ = sender.send(Stage::Browser { url });
            }
            SignInStage::Device { url, code } => {
                let _ = sender.send(Stage::Device { url, code });
            }
        })
        .await
        .map_err(|error| error.to_string())?
    {
        Some(SignInOutcome::Saved(snapshot)) => Ok(Some(snapshot)),
        None => Ok(None),
        _ => Err("The account worker sent an invalid sign-in result.".into()),
    }
}
