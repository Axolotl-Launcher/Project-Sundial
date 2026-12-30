use std::borrow::Cow;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JavaVersionKind {
    Release,
    Snapshot,
    PreRelease,
    ReleaseCandidate,
    OldBeta,
    OldAlpha,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JavaVersion<'input> {
    id: Cow<'input, str>,
    kind: JavaVersionKind,
}

impl<'input> JavaVersion<'input> {
    pub fn new(id: impl Into<Cow<'input, str>>, kind: JavaVersionKind) -> Self {
        Self {
            id: id.into(),
            kind,
        }
    }

    pub fn id(&self) -> &str {
        &self.id
    }

    pub fn kind(&self) -> JavaVersionKind {
        self.kind
    }
}

pub trait JavaVersionParser {
    fn parse<'input>(
        &self,
        id: &'input str,
        manifest_type: Option<&str>,
    ) -> Option<JavaVersion<'input>>;
}

pub struct WithVersionFallback<Primary, Fallback> {
    primary: Primary,
    fallback: Fallback,
}

impl<Primary, Fallback> WithVersionFallback<Primary, Fallback> {
    pub fn new(primary: Primary, fallback: Fallback) -> Self {
        Self { primary, fallback }
    }
}

impl<Primary: JavaVersionParser, Fallback: JavaVersionParser> JavaVersionParser
    for WithVersionFallback<Primary, Fallback>
{
    fn parse<'input>(
        &self,
        id: &'input str,
        manifest_type: Option<&str>,
    ) -> Option<JavaVersion<'input>> {
        self.primary
            .parse(id, manifest_type)
            .or_else(|| self.fallback.parse(id, manifest_type))
    }
}

#[cfg(test)]
#[path = "../../../../tests/backend/contracts/spi/src/mc_version.rs"]
mod tests;
