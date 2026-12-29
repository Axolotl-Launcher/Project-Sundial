// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::fmt;
use std::marker::PhantomData;

use url::Url;

/// A borrowed value whose `Debug` and `Display` output never reveal it.
#[derive(Clone, Copy)]
pub struct Redacted<'a>(PhantomData<&'a str>);

impl fmt::Debug for Redacted<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("[REDACTED]")
    }
}

impl fmt::Display for Redacted<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("[REDACTED]")
    }
}

/// An owned value whose formatting never reveals it.
#[derive(Clone, PartialEq, Eq)]
pub struct Secret<T>(T);

impl<T> Secret<T> {
    pub const fn new(value: T) -> Self {
        Self(value)
    }

    pub const fn expose(&self) -> &T {
        &self.0
    }

    pub fn into_inner(self) -> T {
        self.0
    }
}

impl<T> fmt::Debug for Secret<T> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("[REDACTED]")
    }
}

impl<T> fmt::Display for Secret<T> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("[REDACTED]")
    }
}

/// A URL reduced to scheme, host and port. User info, path, query and
/// fragment can carry credentials or signed tokens, so they are never logged.
#[derive(Clone, Copy)]
pub struct UrlSummary<'a>(&'a str);

impl fmt::Display for UrlSummary<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Ok(url) = Url::parse(self.0) else {
            return formatter.write_str("<invalid-url>");
        };
        let host = url.host_str().unwrap_or("<unknown-host>");
        write!(formatter, "{}://{host}", url.scheme())?;
        if let Some(port) = url.port() {
            write!(formatter, ":{port}")?;
        }
        Ok(())
    }
}

impl fmt::Debug for UrlSummary<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, formatter)
    }
}

pub const fn redact(value: &str) -> Redacted<'_> {
    let _ = value;
    Redacted(PhantomData)
}

pub const fn redact_url(value: &str) -> UrlSummary<'_> {
    UrlSummary(value)
}

// GPUI logs the complete external URI before delivering a non-file drop.
// Filter this diagnostic before either console or file formatting sees it.
pub(crate) struct DropPrivacy;

impl<S: tracing::Subscriber> tracing_subscriber::Layer<S> for DropPrivacy {
    fn event_enabled(
        &self,
        event: &tracing::Event<'_>,
        _: tracing_subscriber::layer::Context<'_, S>,
    ) -> bool {
        if event.metadata().level() != &tracing::Level::ERROR {
            return true;
        }
        let mut visitor = DropDiagnostic(false);
        event.record(&mut visitor);
        !visitor.0
    }
}

struct DropDiagnostic(bool);

impl tracing::field::Visit for DropDiagnostic {
    fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn fmt::Debug) {
        if field.name() == "message" {
            self.0 = format!("{value:?}").starts_with("Failed turn Url {");
        }
    }
}

#[cfg(test)]
#[path = "../../../../tests/backend/owners/observability/src/redact.rs"]
mod tests;
