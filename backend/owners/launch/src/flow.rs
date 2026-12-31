// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::path::{Path, PathBuf};

use axlauncher_spi::game::{LaunchCommand, LaunchError, Launcher};
use axlauncher_spi::{Java, JavaMode};
use axlauncher_storage::{GameDir, GameLayout, ManagedFile};

use crate::HeapPolicy;
use crate::chain::{self, ChainError};
use crate::jar::JarReader;
use crate::language::GameLanguage;
use crate::natives::{self, NativeError};
use crate::plan::{self, Layout, PlanError, Session};
use crate::rules::Target;
use crate::version::{self, Version, VersionError};
mod skin_pack;

const LAUNCHER_NAME: &str = "Axolotl-2.0";

const LAUNCHER_VERSION: &str = env!("CARGO_PKG_VERSION");
#[axlauncher_attributes::compat(
    reason = "Pre-1.17 manifests omit javaVersion and pre-1.13 manifests with flat minecraftArguments expect Java 8",
    remove_when = "Minecraft versions prior to 1.17 (manifests without javaVersion) are dropped"
)]
const LEGACY_JAVA: u32 = 8;

#[derive(Debug, Clone)]
pub struct LaunchRequest {
    pub game_root: GameDir,
    pub instance_directory: PathBuf,
    pub version_id: String,
    pub java_preference: Option<PathBuf>,
    pub player_name: String,
    pub game_language: Option<GameLanguage>,
    pub heap: Option<HeapPolicy>,
    pub game_marker: Option<axlauncher_storage::GameMarker>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LaunchOutcome {
    pub command: LaunchCommand,
    pub natives: usize,
    pub run: axlauncher_spi::game::GameRun,
}

pub struct VersionInspection {
    version: Version,
    parent: Option<String>,
    java: Option<PathBuf>,
}

impl VersionInspection {
    pub fn version(&self) -> &Version {
        &self.version
    }

    pub fn parent(&self) -> Option<&str> {
        self.parent.as_deref()
    }

    pub fn java(&self) -> Option<&Path> {
        self.java.as_deref()
    }
}

#[derive(Debug)]
pub enum FlowError {
    VersionDocument {
        source: VersionError,
    },
    Chain {
        source: ChainError,
    },
    NoJava,
    NoMatchingJava {
        required: u32,
    },
    JavaConfiguration {
        source: std::io::Error,
    },
    NativesPath {
        source: std::io::Error,
    },
    Natives {
        directory: PathBuf,
        source: NativeError,
    },
    Plan {
        source: PlanError,
    },
    GameOptions {
        path: PathBuf,
        source: std::io::Error,
    },
    Launch {
        program: PathBuf,
        source: LaunchError,
    },
}

impl std::fmt::Display for FlowError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::VersionDocument { source } => {
                write!(formatter, "cannot load the version document: {source}")
            }
            Self::Chain { source } => {
                write!(formatter, "cannot resolve the version chain: {source}")
            }
            Self::NoJava => write!(formatter, "no Java found on this system"),
            Self::NoMatchingJava { required } => {
                write!(formatter, "no Java {required} runtime found on this system")
            }
            Self::JavaConfiguration { source } => {
                write!(formatter, "cannot load the Java configuration: {source}")
            }
            Self::NativesPath { source } => write!(formatter, "cannot resolve natives: {source}"),
            Self::Natives { directory, source } => write!(
                formatter,
                "cannot unpack natives into {}: {source}",
                directory.display()
            ),
            Self::Plan { source } => {
                write!(formatter, "cannot assemble the launch command: {source}")
            }
            Self::GameOptions { path, source } => {
                write!(
                    formatter,
                    "cannot prepare game options in {}: {source}",
                    path.display()
                )
            }
            Self::Launch { program, source } => {
                write!(formatter, "{} {source}", program.display())
            }
        }
    }
}

impl std::error::Error for FlowError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::VersionDocument { source } => Some(source),
            Self::Chain { source } => Some(source),
            Self::Natives { source, .. } => Some(source),
            Self::Plan { source } => Some(source),
            Self::GameOptions { source, .. }
            | Self::JavaConfiguration { source }
            | Self::NativesPath { source } => Some(source),
            Self::Launch { source, .. } => Some(source),
            Self::NoJava | Self::NoMatchingJava { .. } => None,
        }
    }
}

// no-trace: delegates to the observed launch flow; desktop launching owns the operation span.
pub async fn launch(
    java: &dyn Java,
    launcher: &impl Launcher,
    request: LaunchRequest,
) -> Result<LaunchOutcome, FlowError> {
    let session = Session::offline(request.player_name.clone());
    launch_with_session(java, launcher, request, &session).await
}

// no-trace: delegates to the observed launch flow; desktop launching owns the operation span.
pub async fn launch_with_session(
    java: &dyn Java,
    launcher: &impl Launcher,
    request: LaunchRequest,
    session: &Session,
) -> Result<LaunchOutcome, FlowError> {
    launch_observed(
        java,
        launcher,
        request,
        session,
        std::sync::Arc::new(|_| {}),
        axlauncher_spi::game::StopSignal::default(),
    )
    .await
}

// no-trace: runs the launch steps; desktop launching owns the operation span.
pub async fn launch_observed(
    java: &dyn Java,
    launcher: &impl Launcher,
    request: LaunchRequest,
    session: &Session,
    observer: std::sync::Arc<axlauncher_spi::game::GameObserver>,
    stop: axlauncher_spi::game::StopSignal,
) -> Result<LaunchOutcome, FlowError> {
    let target = Target::host();
    let (version, _) = load_version(&request)?;
    let executable = java_executable(java, &version, &request)?;
    let natives = unpack_natives(&request, &version, &target)?;
    let mut command = assemble(&executable, &version, &request, session, &target)?;
    prepare_game_language(&request, &version)?;
    skin_pack::prepare(&request, &version, session.offline_skin.as_deref()).map_err(|source| {
        FlowError::GameOptions {
            path: request.instance_directory.clone(),
            source,
        }
    })?;

    let run = launcher
        .launch(axlauncher_spi::game::GameLaunch {
            command: command.clone(),
            console_secret: session.console_secret(),
            observer,
            stop,
        })
        .await
        .map_err(|source| FlowError::Launch {
            program: executable,
            source,
        })?;

    session.redact_command(&mut command);
    Ok(LaunchOutcome {
        command,
        natives,
        run,
    })
}

fn prepare_game_language(request: &LaunchRequest, version: &Version) -> Result<(), FlowError> {
    let Some(language) = &request.game_language else {
        return Ok(());
    };
    let base_time;
    let time = if matches!(request.game_root.layout(), GameLayout::Minecraft { .. }) {
        version.release_time.as_deref()
    } else {
        base_time = version::release_time(&request.game_root, language.minecraft())
            .map_err(|source| FlowError::VersionDocument { source })?;
        base_time.as_deref()
    };
    let path = ManagedFile::InstanceOptions.path(&request.instance_directory);
    language
        .apply(time, &path)
        .map_err(|source| FlowError::GameOptions { path, source })
}

// no-trace: delegates to the preview flow; desktop launching owns the operation span.
pub fn preview(java: &dyn Java, request: &LaunchRequest) -> Result<LaunchCommand, FlowError> {
    let session = Session::offline(request.player_name.clone());
    preview_with_session(java, request, &session)
}

// no-trace: delegates to the preview flow; desktop launching owns the operation span.
pub fn preview_with_session(
    java: &dyn Java,
    request: &LaunchRequest,
    session: &Session,
) -> Result<LaunchCommand, FlowError> {
    let mut request = request.clone();
    request.game_marker = None;
    let (version, _) = load_version(&request)?;
    let executable = java_executable(java, &version, &request)?;
    assemble(
        &executable,
        &version,
        &request,
        &session.redacted(),
        &Target::host(),
    )
}

// no-trace: reads and resolves a local version; desktop launching owns the operation span.
pub fn inspect_version(
    java: &dyn Java,
    request: &LaunchRequest,
) -> Result<VersionInspection, FlowError> {
    let (version, parent) = load_version(request)?;
    let java = java_executable(java, &version, request).ok();
    Ok(VersionInspection {
        version,
        parent,
        java,
    })
}

fn load_version(request: &LaunchRequest) -> Result<(Version, Option<String>), FlowError> {
    let document = version::load(&request.game_root, &request.version_id)
        .map_err(|source| FlowError::VersionDocument { source })?;
    let parent = document.inherits_from.clone();
    let (version, _) = chain::resolve_for_folder(&request.game_root, &request.version_id, document)
        .map_err(|source| match source {
            ChainError::Document { source } => FlowError::VersionDocument { source },
            other => FlowError::Chain { source: other },
        })?;
    Ok((version, parent))
}

fn java_executable(
    java: &dyn Java,
    version: &Version,
    request: &LaunchRequest,
) -> Result<PathBuf, FlowError> {
    if let Some(path) = &request.java_preference
        && let Some(executable) = java.executable_at(path, None, JavaMode::Windowed)
    {
        return Ok(executable);
    }
    if let Some(required) = version.java_version.as_ref().map(|java| java.major) {
        return java
            .executable_for(required, JavaMode::Windowed)
            .ok_or(FlowError::NoMatchingJava { required });
    }
    if let Some(legacy) = legacy_java_runtime(java, version) {
        return Ok(legacy);
    }
    java.executable(JavaMode::Windowed).ok_or(FlowError::NoJava)
}

#[axlauncher_attributes::compat(
    reason = "Pre-1.17 manifests omit javaVersion and pre-1.13 manifests with flat minecraftArguments expect Java 8",
    remove_when = "Minecraft versions prior to 1.17 (manifests without javaVersion) are dropped"
)]
fn legacy_java_runtime(java: &dyn Java, version: &Version) -> Option<PathBuf> {
    version
        .minecraft_arguments
        .as_ref()
        .and_then(|_| java.executable_for(LEGACY_JAVA, JavaMode::Windowed))
}

fn natives_directory(request: &LaunchRequest) -> Result<PathBuf, FlowError> {
    request
        .game_root
        .natives(&request.version_id)
        .map_err(|source| FlowError::NativesPath { source })
}

fn unpack_natives(
    request: &LaunchRequest,
    version: &Version,
    target: &Target,
) -> Result<usize, FlowError> {
    let directory = natives_directory(request)?;
    match natives::extract_version(
        &JarReader,
        &request.game_root,
        &request.version_id,
        &version.libraries,
        target,
    ) {
        Ok(extracted) => Ok(extracted.files.len()),
        Err(source) => Err(FlowError::Natives { directory, source }),
    }
}

fn assemble(
    executable: &Path,
    version: &Version,
    request: &LaunchRequest,
    session: &Session,
    target: &Target,
) -> Result<LaunchCommand, FlowError> {
    let layout = Layout {
        game_marker: request
            .game_marker
            .as_ref()
            .map(axlauncher_storage::GameMarker::jvm_argument),
        java_major: crate::JavaRuntime::inspect(executable).map(|runtime| runtime.major()),
        game_root: request.game_root.clone(),
        game_directory: request.instance_directory.clone(),
        natives_directory: natives_directory(request)?,
        launcher_name: LAUNCHER_NAME.to_owned(),
        launcher_version: LAUNCHER_VERSION.to_owned(),
        version_name: matches!(request.game_root.layout(), GameLayout::Minecraft { .. })
            .then(|| request.version_id.clone()),
    };
    let heap = request
        .heap
        .map(|policy| policy.resolve(executable, version));
    plan::build(executable, version, &layout, session, target, heap)
        .map_err(|source| FlowError::Plan { source })
}

#[cfg(test)]
#[path = "../../../../tests/backend/owners/launch/src/flow/tests.rs"]
mod tests;
