use axlauncher_spi::{LoaderKind, LoaderVersion};

mod forge;
mod neoforge;
mod order;

#[axlauncher_attributes::compat_scope]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MavenArtifact {
    Forge,
    NeoForge,
    #[compat(
        reason = "NeoForge 1.20.1 published as net.neoforged:forge before moving to net.neoforged:neoforge in 1.20.2",
        remove_when = "Minecraft 1.20.1 NeoForge support is dropped"
    )]
    NeoForge1201,
}

pub fn forge_identity(coordinate: &str) -> Option<(&str, &str)> {
    let (game, _) = coordinate.split_once('-')?;
    if !is_path_safe_version(coordinate) || !game.split('.').all(crate::java::is_number) {
        return None;
    }
    let build = forge::Target::new(game).parse(coordinate)?.version;
    Some((game, build))
}

pub fn neoforge_game(build: &str) -> Option<String> {
    if !is_path_safe_version(build) {
        return None;
    }
    neoforge::game_for_build(build)
}

#[derive(Debug)]
pub struct MavenTarget<'game> {
    game: &'game str,
    convention: Convention<'game>,
}

#[derive(Debug)]
enum Convention<'game> {
    Forge(forge::Target),
    NeoForge(neoforge::Target<'game>),
}

impl<'game> MavenTarget<'game> {
    pub fn classify(loader: LoaderKind, game: &'game str) -> Option<Self> {
        let convention = match loader {
            LoaderKind::Forge => Convention::Forge(forge::Target::new(game)),
            LoaderKind::NeoForge => Convention::NeoForge(neoforge::Target::classify(game)?),
            _ => return None,
        };
        Some(Self { game, convention })
    }

    pub fn game(&self) -> &'game str {
        self.game
    }

    pub fn loader(&self) -> LoaderKind {
        match self.convention {
            Convention::Forge(_) => LoaderKind::Forge,
            Convention::NeoForge(_) => LoaderKind::NeoForge,
        }
    }

    pub fn artifact(&self) -> MavenArtifact {
        match &self.convention {
            Convention::Forge(_) => MavenArtifact::Forge,
            Convention::NeoForge(target) => target.artifact(),
        }
    }

    pub fn forge_coordinates(&self, requested: &str) -> Option<(String, Option<String>)> {
        let Convention::Forge(target) = &self.convention else {
            return None;
        };
        if !is_path_safe_version(self.game) || !is_path_safe_version(requested) {
            return None;
        }
        target.coordinates(requested)
    }

    pub fn neoforge_coordinate(&self, requested: &str) -> Option<String> {
        let Convention::NeoForge(target) = &self.convention else {
            return None;
        };
        if !is_path_safe_version(requested) {
            return None;
        }
        target.coordinate(requested)
    }

    // no-trace: Pure filtering and sorting of supplied coordinates.
    pub fn builds(&self, versions: Vec<String>) -> MavenBuilds {
        let mut builds: Vec<_> = versions
            .into_iter()
            .filter_map(|coordinate| self.parse(coordinate))
            .collect();
        builds.sort_unstable_by(|left, right| {
            order::compare(&right.offer.version, &left.offer.version)
                .then_with(|| left.offer.version.cmp(&right.offer.version))
                .then_with(|| right.coordinate.cmp(&left.coordinate))
        });
        MavenBuilds {
            artifact: self.artifact(),
            builds,
        }
    }

    fn parse(&self, coordinate: String) -> Option<MavenBuild> {
        if !is_path_safe_version(&coordinate) {
            return None;
        }
        let details = match &self.convention {
            Convention::Forge(target) => target.parse(&coordinate),
            Convention::NeoForge(target) => target.parse(&coordinate),
        }?;
        let offer = LoaderVersion {
            version: details.version.to_owned(),
            stable: details.stable,
        };
        Some(MavenBuild { coordinate, offer })
    }
}

struct BuildDetails<'version> {
    version: &'version str,
    stable: Option<bool>,
}

pub fn is_path_safe_version(version: &str) -> bool {
    !version.is_empty()
        && !version.ends_with('.')
        && version
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b".+-_".contains(&byte))
}

#[derive(Debug)]
pub struct MavenBuilds {
    artifact: MavenArtifact,
    builds: Vec<MavenBuild>,
}

impl MavenBuilds {
    // no-trace: In-memory collection query.
    pub fn is_empty(&self) -> bool {
        self.builds.is_empty()
    }

    // no-trace: In-memory version selection.
    pub fn preferred(&self) -> Option<&MavenBuild> {
        self.builds
            .iter()
            .find(|build| build.offer.stable == Some(true))
            .or_else(|| self.builds.first())
    }

    // no-trace: Pure lookup in validated coordinates.
    pub fn find(&self, requested: &str) -> Option<&MavenBuild> {
        if let Some(exact) = self
            .builds
            .iter()
            .find(|build| build.coordinate == requested)
        {
            return Some(exact);
        }
        self.builds.iter().find(|build| {
            build.offer.version == requested
                || neoforge::matches_alias(self.artifact, &build.coordinate, requested)
        })
    }

    // no-trace: In-memory projection of loader builds.
    pub fn into_offers(self) -> Vec<LoaderVersion> {
        let mut offers: Vec<_> = self.builds.into_iter().map(|build| build.offer).collect();
        offers.dedup_by(|left, right| left.version == right.version);
        offers
    }
}

#[derive(Debug)]
pub struct MavenBuild {
    coordinate: String,
    offer: LoaderVersion,
}

impl MavenBuild {
    pub fn coordinate(&self) -> &str {
        &self.coordinate
    }
}

#[cfg(test)]
#[path = "../../../../../tests/backend/owners/minecraft/version/src/maven.rs"]
mod tests;
