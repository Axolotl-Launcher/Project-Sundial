// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! One observation per logical query, regardless of the number of worker frames.

use super::InvalidSlice;
use axlauncher_worker::seed_map::QueryScope;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QueryError {
    InvalidInput,
    Unavailable,
    MissingLoot,
    InvalidReply,
}

impl QueryError {
    pub const fn kind(self) -> &'static str {
        match self {
            Self::InvalidInput => "invalid_input",
            Self::Unavailable => "worker_unavailable",
            Self::MissingLoot => "missing_loot",
            Self::InvalidReply => "invalid_reply",
        }
    }
}

impl From<InvalidSlice> for QueryError {
    fn from(value: InvalidSlice) -> Self {
        Self::from(&value)
    }
}

impl From<&InvalidSlice> for QueryError {
    fn from(value: &InvalidSlice) -> Self {
        match value {
            InvalidSlice::Seed | InvalidSlice::Version | InvalidSlice::Coordinates => {
                Self::InvalidInput
            }
            InvalidSlice::Engine(_) => Self::Unavailable,
        }
    }
}

pub(crate) struct Query {
    pub scope: QueryScope,
}

impl Query {
    pub fn start(name: &'static str) -> Self {
        Self {
            scope: QueryScope::start(name),
        }
    }

    pub fn resolve<T>(self, result: Result<T, QueryError>) -> Result<T, QueryError> {
        self.record_outcome(result, |&error| error)
    }

    /// Keep the caller's error intact while reporting only its bounded category.
    pub(super) fn record_outcome<T, E>(
        self,
        result: Result<T, E>,
        classify: impl FnOnce(&E) -> QueryError,
    ) -> Result<T, E> {
        self.finish(result.as_ref().err().map(classify));
        result
    }

    pub fn finish(self, error: Option<QueryError>) {
        match error {
            None => self.scope.success(),
            Some(error @ QueryError::InvalidInput) => self.scope.reject(error.kind()),
            Some(error) => self.scope.fail(error.kind()),
        }
    }
}

#[cfg(test)]
#[path = "../../../../../tests/backend/owners/lab/seed_map/src/query.rs"]
mod tests;
