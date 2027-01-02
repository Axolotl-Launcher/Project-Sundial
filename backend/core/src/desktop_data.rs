use std::{fs::File, path::Path};

use axlauncher_minecraft_instances as minecraft;
use axlauncher_observability::{Metrics, OperationGuard, metric};
use axlauncher_spi::LoaderKind;
use axlauncher_state::profile;
use axlauncher_storage::{DataDir, DataPath, RunMode, WorkspaceAccess};

pub(super) fn lock_active_workspace(data: &DataDir) -> Result<Option<File>, String> {
    if data.mode() != RunMode::Installed {
        return Ok(None);
    }
    let guard = axlauncher_storage::lock_workspace(data, WorkspaceAccess::Shared)
        .map_err(|error| format!("Workspace is in use: {error}"))?;
    let locations =
        axlauncher_state::locations::load_locations(data).map_err(|error| error.to_string())?;
    let active = locations
        .workspace()
        .unwrap_or(data.path(DataPath::DefaultWorkspace));
    if active != data.path(DataPath::Workspace) {
        return Err(
            "The workspace has changed. Restart the launcher to use the new location.".into(),
        );
    }
    Ok(Some(guard))
}

pub(super) fn profile_game(
    minecraft: Option<&str>,
    loader: Option<&minecraft::Loader>,
) -> Option<profile::Game> {
    let base = profile::Game::new(minecraft?);
    Some(match loader {
        Some(loader) => base.with_loader(
            loader_kind(loader.kind).as_str(),
            Some(loader.build.clone()),
        ),
        None => base,
    })
}

pub(super) fn content_target(
    minecraft: Option<&str>,
    loader: Option<&str>,
) -> Option<axlauncher_instance_content::targets::GameTarget> {
    Some(axlauncher_instance_content::targets::GameTarget {
        minecraft: minecraft?.to_owned(),
        loader: loader.map(str::to_owned),
    })
}

pub(super) fn loader_kind(kind: minecraft::LoaderKind) -> LoaderKind {
    match kind {
        minecraft::LoaderKind::Fabric => LoaderKind::Fabric,
        minecraft::LoaderKind::Quilt => LoaderKind::Quilt,
        minecraft::LoaderKind::Forge => LoaderKind::Forge,
        minecraft::LoaderKind::NeoForge => LoaderKind::NeoForge,
    }
}

#[derive(Clone)]
pub struct GameSelection(pub(super) axlauncher_state::profile::Game);

impl GameSelection {
    pub const VANILLA_KIND: &str = axlauncher_state::profile::Game::VANILLA_KIND;

    pub fn new(version: &str) -> Self {
        Self(axlauncher_state::profile::Game::new(version))
    }

    pub fn with_loader(self, kind: &str, version: Option<String>) -> Self {
        Self(self.0.with_loader(kind, version))
    }

    // no-trace: lightweight value or path helper owned by the traced caller
    pub fn with_adjunct(self, kind: &str, version: Option<String>) -> Self {
        Self(self.0.with_adjunct(kind, version))
    }

    pub fn minecraft(&self) -> &str {
        &self.0.minecraft
    }

    // no-trace: lightweight value or path helper owned by the traced caller
    pub fn loader(&self) -> Option<(&str, Option<&str>)> {
        self.0
            .loader
            .as_ref()
            .map(|loader| (loader.kind.as_str(), loader.version.as_deref()))
    }

    // no-trace: lightweight value or path helper owned by the traced caller
    pub fn adjuncts(&self) -> &[profile::Loader] {
        self.0.adjuncts()
    }
}

impl From<axlauncher_state::profile::Game> for GameSelection {
    fn from(game: axlauncher_state::profile::Game) -> Self {
        Self(game)
    }
}

#[derive(Clone, Debug)]
pub struct DataRoot(pub(super) DataDir);

impl DataRoot {
    pub fn identity(&self) -> &Path {
        self.0.identity()
    }

    pub fn workspace(&self) -> &Path {
        self.0.path(DataPath::Workspace)
    }

    pub fn profiles(&self) -> &Path {
        self.0.path(DataPath::Profiles)
    }

    pub fn game_root(&self) -> &Path {
        self.0.game().root()
    }

    // no-trace: Pure DataRoot path accessor with no business operation.
    pub fn cache(&self) -> &Path {
        self.0.path(DataPath::Cache)
    }

    pub fn same_content_scope(&self, other: &Self) -> bool {
        self.identity() == other.identity()
            && self.profiles() == other.profiles()
            && self.0.path(DataPath::Cache) == other.0.path(DataPath::Cache)
    }
}

impl From<DataDir> for DataRoot {
    fn from(value: DataDir) -> Self {
        Self(value)
    }
}

pub(super) fn observe_storage<T, E>(
    operation: OperationGuard,
    work: impl FnOnce() -> Result<T, E>,
) -> Result<T, E> {
    let result = {
        let _scope = operation.enter();
        work()
    };
    let metrics = Metrics::global();
    metrics
        .histogram(metric::STORAGE_DURATION)
        .observe(operation.elapsed());
    if result.is_ok() {
        operation.success();
    } else {
        operation.record_error("storage");
        metrics.counter(metric::STORAGE_FAILURES).inc();
    }
    result
}

const MAX_EXPORT_NAME_BYTES: usize = 255;

fn validate_export_name(path: &Path) -> std::io::Result<()> {
    use std::io::ErrorKind;
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or(ErrorKind::InvalidInput)?;
    if name.len() > MAX_EXPORT_NAME_BYTES || !axlauncher_domain::is_portable_directory_name(name) {
        return Err(ErrorKind::InvalidInput.into());
    }
    let parent = axlauncher_storage::AtomicFile::destination_directory(path);
    let entries = match axlauncher_storage::folder_entry_names(parent) {
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(()),
        result => result?,
    };
    let key = name.to_lowercase();
    for entry in entries {
        if entry?
            .to_str()
            .is_some_and(|other| other != name && other.to_lowercase() == key)
        {
            return Err(ErrorKind::AlreadyExists.into());
        }
    }
    Ok(())
}

pub(super) fn write_export(
    operation: OperationGuard,
    path: &Path,
    bytes: &[u8],
) -> std::io::Result<()> {
    use std::io::Write;
    observe_storage(operation, || {
        validate_export_name(path)?;
        let mut output = axlauncher_storage::AtomicFile::new(path)?;
        output.file().write_all(bytes)?;
        output.commit(path)
    })
}
