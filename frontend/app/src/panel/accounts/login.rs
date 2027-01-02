// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::sync::Arc;

use axlauncher_core::desktop::accounts::{
    AccountKey, SignInCommit, SignInOutcome, SignInRequest, SignInStage,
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
    expected: Option<AccountKey>,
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
        method: Method,
        expected: Option<AccountKey>,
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
        if !attempt.cancellation.0.is_pending() {
            return;
        }
        match &stage {
            Stage::Browser { url } => cx.open_url(url),
            Stage::Device { .. } => attempt.method = Method::Device,
            Stage::Starting => (),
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
        if let Some(attempt) = self.login.take()
            && let Some(method) = attempt.restart
            && !attempt.cancellation.0.is_saving()
        {
            self.finish_account_change(None, None, cx);
            self.sign_in(method, attempt.expected, cx);
            return;
        }
        match result {
            Ok(snapshot) => {
                self.adding = self.adding && snapshot.is_none();
                self.finish_account_change(snapshot, None, cx);
            }
            Err(error) => self.finish_account_change(None, Some(error), cx),
        }
    }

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
            axlauncher_expected_discard::discard_expected(
                view.update(cx, |view, cx| view.show_sign_in(&service, stage, cx)),
                axlauncher_expected_discard::DiscardReason::EntityGone,
            );
        }
        let result = task.await;
        axlauncher_expected_discard::discard_expected(
            view.update(cx, |view, cx| view.finish_sign_in(&service, result, cx)),
            axlauncher_expected_discard::DiscardReason::EntityGone,
        );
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
                axlauncher_expected_discard::discard_expected(
                    sender.send(Stage::Browser { url }),
                    axlauncher_expected_discard::DiscardReason::ReceiverGone,
                );
            }
            SignInStage::Device { url, code } => {
                axlauncher_expected_discard::discard_expected(
                    sender.send(Stage::Device { url, code }),
                    axlauncher_expected_discard::DiscardReason::ReceiverGone,
                );
            }
        })
        .await
        .map_err(|error| error.to_string())?
    {
        Some(SignInOutcome::Saved(snapshot)) => Ok(Some(snapshot)),
        None => Ok(None),
        _ => Err("The account service sent an invalid sign-in result.".into()),
    }
}

#[cfg(test)]
#[path = "../../../../../tests/frontend/app/src/panel/accounts/login.rs"]
mod tests;
