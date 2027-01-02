// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::path::{Path, PathBuf};

use axlauncher_attributes::{compat, compat_scope};
use axlauncher_network_spi::ServiceHost;
use axlauncher_spi::game::LaunchCommand;
use axlauncher_storage::{GameDir, GameLayout, VersionPath};

use crate::arguments::{self, Values};
use crate::classpath;
use crate::rules::Target;
use crate::version::{Version, assets};

pub mod quick_play;
use quick_play::Destination;

#[derive(Debug, Clone)]
pub struct Layout {
    pub game_marker: Option<String>,
    pub java_major: Option<u32>,
    pub game_root: GameDir,
    pub game_directory: PathBuf,
    pub natives_directory: PathBuf,
    pub launcher_name: String,
    pub launcher_version: String,
    pub version_name: Option<String>,
}

#[derive(Clone)]
pub struct Session {
    quick_play: Option<Destination>,
    pub(crate) offline_skin: Option<Vec<u8>>,
    player_name: String,
    uuid: String,
    access_token: String,
    user_type: &'static str,
    agent: Option<YggdrasilAgent>,
    xuid: Option<String>,
    fallen_proxy: Option<ServiceHost>,
}

const REDACTED_TOKEN: &str = "[redacted]";

#[derive(Clone)]
pub struct YggdrasilAgent {
    path: PathBuf,
    root: String,
    metadata: Option<String>,
}

impl YggdrasilAgent {
    pub fn new(path: PathBuf, root: impl Into<String>) -> Self {
        Self {
            path,
            root: root.into(),
            metadata: None,
        }
    }

    pub fn with_metadata(mut self, encoded: String) -> Self {
        self.metadata = Some(encoded);
        self
    }

    fn arguments(&self) -> impl Iterator<Item = String> {
        let agent = format!("-javaagent:{}={}", self.path.display(), self.root);
        let metadata = self
            .metadata
            .as_ref()
            .map(|value| format!("-Dauthlibinjector.yggdrasil.prefetched={value}"));
        [agent, "-Dauthlibinjector.side=client".to_owned()]
            .into_iter()
            .chain(metadata)
    }
}

impl Session {
    pub fn with_destination(mut self, target: Option<Destination>) -> Self {
        self.quick_play = target;
        self
    }
    pub fn with_offline_skin(mut self, skin: Option<Vec<u8>>) -> Self {
        self.offline_skin = skin;
        self
    }
    // no-trace: pure diagnostic identity projection
    pub fn diagnostic_identity(&self) -> (&str, &str, Option<&str>) {
        (&self.player_name, &self.uuid, self.xuid.as_deref())
    }
    pub fn offline(player_name: impl Into<String>) -> Self {
        Self::offline_profile(player_name, "00000000-0000-0000-0000-000000000000")
    }

    pub fn offline_profile(player_name: impl Into<String>, uuid: impl Into<String>) -> Self {
        Self {
            player_name: player_name.into(),
            uuid: uuid.into(),
            access_token: "0".into(),
            offline_skin: None,
            quick_play: None,
            user_type: "legacy",
            agent: None,
            xuid: None,
            fallen_proxy: None,
        }
    }

    pub fn microsoft(
        player_name: impl Into<String>,
        uuid: impl Into<String>,
        access_token: String,
    ) -> Self {
        Self {
            player_name: player_name.into(),
            uuid: uuid.into(),
            access_token,
            user_type: "msa",
            offline_skin: None,
            quick_play: None,
            agent: None,
            xuid: None,
            fallen_proxy: None,
        }
    }

    pub fn microsoft_preview(player_name: impl Into<String>, uuid: impl Into<String>) -> Self {
        Self::microsoft(player_name, uuid, REDACTED_TOKEN.to_owned())
    }

    pub fn yggdrasil(
        player_name: impl Into<String>,
        uuid: impl Into<String>,
        access_token: String,
        agent: YggdrasilAgent,
    ) -> Self {
        Self {
            player_name: player_name.into(),
            uuid: uuid.into(),
            access_token,
            user_type: "legacy",
            agent: Some(agent),
            offline_skin: None,
            quick_play: None,
            xuid: None,
            fallen_proxy: None,
        }
    }

    pub fn yggdrasil_preview(
        player_name: impl Into<String>,
        uuid: impl Into<String>,
        agent: YggdrasilAgent,
    ) -> Self {
        Self::yggdrasil(player_name, uuid, REDACTED_TOKEN.to_owned(), agent)
    }

    pub(super) fn redacted(&self) -> Self {
        let mut session = self.clone();
        if self.has_online_token() {
            session.access_token = REDACTED_TOKEN.to_owned();
        }
        session
    }

    fn has_online_token(&self) -> bool {
        self.user_type == "msa" || self.agent.is_some()
    }

    pub fn console_secret(&self) -> Option<&str> {
        (self.has_online_token() && !self.access_token.is_empty())
            .then_some(self.access_token.as_str())
    }

    pub fn with_xuid(mut self, xuid: Option<String>) -> Self {
        self.xuid = xuid;
        self
    }

    pub fn with_fallen_proxy(mut self, host: Option<ServiceHost>) -> Self {
        self.fallen_proxy = host.filter(|_| self.user_type == "msa");
        self
    }

    pub(super) fn redact_command(&self, command: &mut LaunchCommand) {
        if !self.has_online_token() || self.access_token.is_empty() {
            return;
        }
        for argument in command
            .args
            .iter_mut()
            .filter(|argument| argument.contains(&self.access_token))
        {
            *argument = argument.replace(&self.access_token, REDACTED_TOKEN);
        }
    }
}

#[derive(Debug)]
pub enum PlanError {
    NoClientJar { path: PathBuf },
    NoLibrary { path: PathBuf },
}

impl std::fmt::Display for PlanError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoClientJar { path } => {
                write!(formatter, "no client jar at {}", path.display())
            }
            Self::NoLibrary { path } => {
                write!(formatter, "no required library at {}", path.display())
            }
        }
    }
}

impl std::error::Error for PlanError {}

// no-trace: assembles the launch command; desktop launching owns the operation span.
pub fn build(
    java: &Path,
    version: &Version,
    layout: &Layout,
    session: &Session,
    target: &Target,
    heap: Option<crate::HeapDefaults>,
) -> Result<LaunchCommand, PlanError> {
    let client_jar = layout
        .game_root
        .version_path(version.jar_id(), VersionPath::ClientJar);
    if !client_jar.is_file() {
        return Err(PlanError::NoClientJar { path: client_jar });
    }

    let libraries = layout.game_root.libraries();
    if matches!(layout.game_root.layout(), GameLayout::Minecraft { .. })
        && let Some(path) = classpath::first_missing_library(libraries, &version.libraries, target)
    {
        return Err(PlanError::NoLibrary { path });
    }
    let classpath = classpath::build(libraries, &version.libraries, &client_jar, target);
    let values = version_values(version, layout, &classpath, target)
        .with("primary_jar", client_jar.display().to_string());
    let values = account_values(values, session);
    let jvm_values = values.clone().with("version_name", version.jar_id());
    let empty = crate::version::Arguments::default();
    let arguments = version.arguments.as_ref().unwrap_or(&empty);

    let mut args = jvm_arguments(arguments, target, &jvm_values);
    if let Some(heap) = heap {
        let defaults = crate::java::memory::jvm_defaults(&args, heap);
        args.splice(..0, defaults.into_iter().flatten());
    }
    args.extend(session.agent.iter().flat_map(YggdrasilAgent::arguments));
    if let Some(host) = &session.fallen_proxy {
        append_fallen_proxy_arguments(&mut args, host.as_ref());
    }
    args.extend(assets::logging_argument(version, &layout.game_root));
    args.extend(layout.game_marker.clone());
    args.extend(console_encoding(layout.java_major));
    args.push(version.main_class.clone());

    args.extend(game_arguments(
        &arguments.game,
        version.minecraft_arguments.as_deref(),
        target,
        &values,
    ));
    if let Some(target) = &session.quick_play {
        args.extend(target.arguments().map(str::to_owned));
    }

    Ok(LaunchCommand {
        program: java.display().to_string(),
        args,
        working_directory: layout.game_directory.clone(),
        environment: Vec::new(),
    })
}

#[compat_scope]
fn game_arguments(
    arguments: &[crate::version::Argument],
    legacy: Option<&str>,
    target: &Target,
    values: &Values,
) -> Vec<String> {
    let modern = arguments::resolved(arguments, target, values);
    match legacy {
        #[compat(
            reason = "Pre-1.13 manifests and hybrid loader profiles declare game CLI flags in flat minecraftArguments",
            remove_when = "Minecraft versions prior to 1.13 (17w43a) are dropped"
        )]
        Some(legacy) => {
            let mut game = arguments::legacy_game(legacy, &modern, values);
            game.extend(modern);
            game
        }
        None => modern,
    }
}

fn append_fallen_proxy_arguments(args: &mut Vec<String>, host: &str) {
    args.push("-Dminecraft.api.env=custom".to_owned());
    append_legacy_authlib_service_hosts(args, host);
    args.push(format!(
        "-Dminecraft.api.discovery.host=https://discovery.{host}/minecraft/client"
    ));
}

#[compat(
    reason = "Minecraft 1.16 through 26.2 Authlib reads individual -Dminecraft.api.<service>.host properties instead of discovery.host",
    remove_when = "Minecraft versions prior to 26.3 are dropped"
)]
fn append_legacy_authlib_service_hosts(args: &mut Vec<String>, host: &str) {
    for service in ["auth", "account", "session", "services", "profiles"] {
        args.push(format!(
            "-Dminecraft.api.{service}.host=https://{service}.{host}"
        ));
    }
}

fn jvm_arguments(
    arguments: &crate::version::Arguments,
    target: &Target,
    values: &Values,
) -> Vec<String> {
    if !arguments.jvm.is_empty() {
        return arguments::resolved(&arguments.jvm, target, values);
    }
    legacy_default_jvm_arguments(values)
}

#[compat(
    reason = "Pre-1.13 manifests omit arguments.jvm and expect the launcher to supply -Djava.library.path and -cp",
    remove_when = "Minecraft versions prior to 1.13 (17w43a) are dropped"
)]
fn legacy_default_jvm_arguments(values: &Values) -> Vec<String> {
    [
        "-Djava.library.path=${natives_directory}",
        "-cp",
        "${classpath}",
    ]
    .map(|argument| arguments::substitute(argument, values))
    .into()
}

fn account_values(mut values: Values, session: &Session) -> Values {
    values.omit("clientid");
    if let Some(xuid) = &session.xuid {
        values = values.with("auth_xuid", xuid.clone());
    } else {
        values.omit("auth_xuid");
    }
    let values = values
        .with("auth_player_name", session.player_name.clone())
        .with("auth_uuid", session.uuid.clone())
        .with("auth_access_token", session.access_token.clone())
        .with("user_type", session.user_type)
        .with("user_properties", "{}");
    with_legacy_account_placeholders(values, session)
}

fn version_values(version: &Version, layout: &Layout, classpath: &str, target: &Target) -> Values {
    let assets_index = assets::assets_index_id(version);
    let assets_root = layout.game_root.assets();
    let game_assets = assets::flat_assets(&layout.game_root, &layout.game_directory, &assets_index)
        .unwrap_or_else(|| assets_root.to_owned());
    let libraries = layout.game_root.libraries().display().to_string();

    let values = Values::new()
        .with("classpath", classpath)
        .with(
            "classpath_separator",
            classpath::separator(&target.os).to_string(),
        )
        .with(
            "natives_directory",
            layout.natives_directory.display().to_string(),
        )
        .with("library_directory", libraries.clone())
        .with("launcher_name", layout.launcher_name.clone())
        .with("launcher_version", layout.launcher_version.clone())
        .with(
            "game_directory",
            layout.game_directory.display().to_string(),
        )
        .with("assets_root", assets_root.display().to_string())
        .with("game_assets", game_assets.display().to_string())
        .with("assets_index_name", assets_index)
        .with(
            "version_name",
            layout.version_name.as_deref().unwrap_or(&version.id),
        )
        .with("version_type", version.kind.clone());
    with_legacy_libraries_alias(values, libraries)
}

#[compat(
    reason = "Third-party loader profiles spell the library root placeholder as ${libraries_directory}",
    remove_when = "Support for non-standard ${libraries_directory} manifest placeholders is dropped"
)]
fn with_legacy_libraries_alias(values: Values, libraries: String) -> Values {
    values.with("libraries_directory", libraries)
}

#[compat(
    reason = "Pre-1.7.2 manifests and historical tweaker profiles read ${auth_session}, ${access_token}, or ${accessToken}",
    remove_when = "Minecraft versions prior to 1.7.2 and historical token placeholder aliases are dropped"
)]
fn with_legacy_account_placeholders(values: Values, session: &Session) -> Values {
    let auth_session = if session.has_online_token() {
        format!("token:{}:{}", session.access_token, session.uuid)
    } else {
        "-".to_owned()
    };
    values
        .with("access_token", session.access_token.clone())
        .with("accessToken", session.access_token.clone())
        .with("auth_session", auth_session)
}

#[cfg(test)]
#[path = "../../../../tests/backend/owners/launch/src/plan/tests.rs"]
mod tests;

fn console_encoding(major: Option<u32>) -> Vec<String> {
    let mut arguments = Vec::new();
    if major.is_none_or(|major| major >= 19) {
        arguments.extend([
            "-Dstdout.encoding=UTF-8".to_owned(),
            "-Dstderr.encoding=UTF-8".to_owned(),
        ]);
    }
    if major.is_none_or(|major| major < 19) {
        arguments.extend(older_console_encoding());
    }
    arguments
}

#[compat(
    reason = "Java 18 and older read sun.stdout.encoding",
    remove_when = "Java 18 runtimes are dropped"
)]
fn older_console_encoding() -> [String; 2] {
    [
        "-Dsun.stdout.encoding=UTF-8".to_owned(),
        "-Dsun.stderr.encoding=UTF-8".to_owned(),
    ]
}
