// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

/// Selects the source policy for a buffered request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FetchKind {
    Metadata,
    File,
    /// Installer metadata with no independently trusted digest.
    UnverifiedMetadata,
    /// An artifact with no independently trusted digest.
    UnverifiedFile,
}

/// An alternate URL that serves the same resource as the supplied URL.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DownloadMirror {
    pub url: String,
    pub preferred: bool,
}

/// A DNS hostname supplied for an HTTPS mirror or proxy.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(try_from = "String")]
pub struct ServiceHost(String);

impl TryFrom<String> for ServiceHost {
    type Error = &'static str;
    fn try_from(value: String) -> Result<Self, Self::Error> {
        value.parse()
    }
}
impl std::str::FromStr for ServiceHost {
    type Err = &'static str;
    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let invalid = "invalid service hostname";
        let (_, suffix) = value.rsplit_once('.').ok_or(invalid)?;
        if value.len() > 253
            || !suffix.bytes().any(|b| b.is_ascii_alphabetic())
            || !value.split('.').all(valid_label)
        {
            return Err(invalid);
        }
        Ok(Self(value.to_ascii_lowercase()))
    }
}
impl AsRef<str> for ServiceHost {
    fn as_ref(&self) -> &str {
        &self.0
    }
}
fn valid_label(label: &str) -> bool {
    let bytes = label.as_bytes();
    bytes.len() <= 63
        && bytes.first().is_some_and(u8::is_ascii_alphanumeric)
        && bytes.last().is_some_and(u8::is_ascii_alphanumeric)
        && bytes
            .iter()
            .all(|byte| byte.is_ascii_alphanumeric() || *byte == b'-')
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Original,
    Mirror,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Tier {
    Primary,
    Fallback,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gate {
    Ready,
    Probe,
    Open(std::time::Duration),
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DownloadCandidate {
    pub url: String,
    pub role: Role,
    pub tier: Tier,
    pub community: bool,
    pub gate: Gate,
}
impl From<&str> for DownloadCandidate {
    fn from(url: &str) -> Self {
        Self {
            url: url.into(),
            role: Role::Original,
            tier: Tier::Primary,
            community: false,
            gate: Gate::Ready,
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DownloadObservation {
    Throughput {
        bytes: u64,
        active: std::time::Duration,
    },
    IntegrityMismatch,
    LostRace,
    RangeUnsupported,
}
#[derive(Debug, Default, Clone, Copy)]
pub struct Estimate {
    pub ttfb: Option<std::time::Duration>,
    pub bytes_per_second: Option<f64>,
    pub empirical: bool,
}
