//! Desktop sign-in requests and observations without the worker wire protocol.

use axlauncher_accounts::model::{Action, SignInCommit as Cancellation};

use super::{AccountKey, AccountSnapshot, ChoiceId, Method, Profile, SignInProxy};

#[derive(Clone, Default)]
pub struct SignInCommit(pub(super) Cancellation);

impl SignInCommit {
    pub fn cancel(&self) {
        self.0.cancel();
    }

    pub fn is_pending(&self) -> bool {
        self.0.is_pending()
    }

    pub fn is_saving(&self) -> bool {
        self.0.is_saving()
    }
}

pub enum SignInRequest {
    Microsoft {
        method: Method,
        expected: Option<AccountKey>,
        proxy: Option<SignInProxy>,
    },
    Yggdrasil {
        url: String,
        username: String,
        password: String,
        expected: Option<AccountKey>,
    },
    Choose {
        choice: ChoiceId,
        profile: Profile,
    },
}

impl From<SignInRequest> for Action {
    fn from(request: SignInRequest) -> Self {
        match request {
            SignInRequest::Microsoft {
                method,
                expected,
                proxy,
            } => Self::Microsoft {
                method,
                expected,
                proxy,
            },
            SignInRequest::Yggdrasil {
                url,
                username,
                password,
                expected,
            } => Self::Yggdrasil {
                url,
                username,
                password,
                expected,
            },
            SignInRequest::Choose { choice, profile } => Self::Choose { choice, profile },
        }
    }
}

pub enum SignInStage {
    Browser { url: String },
    Device { url: String, code: String },
}

pub enum SignInOutcome {
    Saved(AccountSnapshot),
    Profiles {
        choice: ChoiceId,
        profiles: Vec<Profile>,
    },
}
