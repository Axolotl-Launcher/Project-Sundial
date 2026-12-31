// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::path::Path;

use axlauncher_download_spi::FileDownloader;
use axlauncher_install::prepare::Progress;
use axlauncher_launch::contained::ContainedChild;
use axlauncher_launch::{SystemJava, chain, version::Version};
use axlauncher_spi::{AdjunctLoader, LoaderKind};
use axlauncher_storage::{GameDir, VersionPath, write_atomic};

use crate::loader::{self, LoaderInstallError};
use crate::processors;

use super::{Install, Target};

impl<D: FileDownloader> Install<'_, D> {
    pub(super) async fn adjuncts(
        &self,
        target: &Target,
        java: &SystemJava,
        mods: Option<&Path>,
    ) -> Result<(), String> {
        let adjuncts = target.adjuncts();
        if adjuncts.is_empty() {
            return Ok(());
        }
        let mods = mods.ok_or("Additional loaders need the instance's mods directory.")?;
        for adjunct in adjuncts {
            self.ensure_active()?;
            self.adjunct(target, adjunct, java, mods).await?;
        }
        Ok(())
    }

    async fn adjunct(
        &self,
        target: &Target,
        adjunct: &AdjunctLoader,
        java: &SystemJava,
        mods: &Path,
    ) -> Result<(), String> {
        match adjunct.kind {
            LoaderKind::OptiFine => {
                self.optifine(
                    target.game_version(),
                    adjunct.version.as_deref(),
                    java,
                    mods,
                )
                .await
            }
            kind => Err(format!(
                "{kind} cannot be installed as an additional loader."
            )),
        }
    }

    fn ensure_active(&self) -> Result<(), String> {
        if self.cancel.is_pending() {
            Ok(())
        } else {
            Err("Installation cancelled.".into())
        }
    }

    async fn optifine(
        &self,
        game_version: &str,
        requested: Option<&str>,
        java: &SystemJava,
        mods: &Path,
    ) -> Result<(), String> {
        let releases = axlauncher_loader::optifine::releases(&self.network, game_version)
            .await
            .map_err(|error| error.to_string())?;
        self.ensure_active()?;
        let release = axlauncher_loader::optifine::select(game_version, &releases, requested)
            .ok_or_else(|| format!("No OptiFine version supports Minecraft {game_version}."))?;
        let plan = axlauncher_loader::optifine::plan(game_version, &release).ok_or_else(|| {
            format!(
                "The OptiFine release {} cannot be installed.",
                release.version
            )
        })?;
        let module = mods.join(&plan.module);
        if installed(&module) {
            return Ok(());
        }
        self.host.progress(Progress::Loader);
        let game = self.data.game();
        let library = game.libraries().join(&plan.library);
        self.optifine_library(game, &plan, &library, game_version, java)
            .await?;
        self.ensure_active()?;
        let bytes = std::fs::read(&library)
            .map_err(|error| format!("Cannot read {}: {error}", library.display()))?;
        self.ensure_active()?;
        publish(&module, &bytes)
    }

    async fn optifine_library(
        &self,
        game: &GameDir,
        plan: &axlauncher_loader::optifine::Plan,
        library: &Path,
        game_version: &str,
        java: &SystemJava,
    ) -> Result<(), String> {
        if installed(library) {
            return Ok(());
        }
        self.ensure_active()?;
        let installer = loader::installer_bytes(&self.host, game, &plan.installer)
            .await
            .map_err(|error| self.host.loader_error(error))?;
        let bytes = match axlauncher_loader::optifine::output(&installer) {
            axlauncher_loader::optifine::Output::Installer => installer,
            axlauncher_loader::optifine::Output::Patcher => {
                let installer_path = game.libraries().join(&plan.installer.path);
                self.patch_optifine(game, &installer_path, game_version, java)
                    .await?
            }
        };
        if !axlauncher_loader::optifine::complete(&bytes) {
            return Err("The OptiFine installation did not produce a usable jar.".into());
        }
        publish(library, &bytes)
    }

    async fn patch_optifine(
        &self,
        game: &GameDir,
        installer: &Path,
        game_version: &str,
        java: &SystemJava,
    ) -> Result<Vec<u8>, String> {
        let version =
            chain::load_resolved(game, game_version).map_err(|error| error.to_string())?;
        let executable = self.patch_java(&version, java).await?;
        self.host.progress(Progress::Processors);
        let client = game.version_path(game_version, VersionPath::ClientJar);
        let output = installer.with_extension("patched.jar");
        let _ = std::fs::remove_file(&output);
        let patched = async {
            run_patcher(&executable, installer, &client, &output, self.cancel).await?;
            std::fs::read(&output)
                .map_err(|error| format!("Cannot read {}: {error}", output.display()))
        }
        .await;
        if let Err(error) = std::fs::remove_file(&output)
            && error.kind() != std::io::ErrorKind::NotFound
            && patched.is_ok()
        {
            return Err(format!("Cannot remove {}: {error}", output.display()));
        }
        patched
    }

    async fn patch_java(
        &self,
        version: &Version,
        java: &SystemJava,
    ) -> Result<std::path::PathBuf, String> {
        match loader::processor_java(java, version) {
            Ok(path) => Ok(path),
            Err(LoaderInstallError::Java { required }) => {
                let refreshed = self.provision(required).await?;
                loader::processor_java(&refreshed, version).map_err(|error| error.to_string())
            }
            Err(error) => Err(error.to_string()),
        }
    }
}

async fn run_patcher(
    java: &Path,
    installer: &Path,
    client: &Path,
    output: &Path,
    cancel: &axlauncher_worker::Cancellation,
) -> Result<(), String> {
    let mut command = std::process::Command::new(java);
    #[cfg(windows)]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        use std::os::windows::process::CommandExt;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    axlauncher_storage::sanitize_child_environment(&mut command)
        .arg("-cp")
        .arg(installer)
        .arg(axlauncher_loader::optifine::patcher_class())
        .arg(client)
        .arg(installer)
        .arg(output)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped());
    if !cancel.is_pending() {
        return Err("Installation cancelled.".into());
    }
    let mut child = ContainedChild::spawn(command)
        .map_err(|error| format!("Cannot start the OptiFine patcher: {error}"))?;
    let diagnostics = child
        .take_stderr()
        .map(|stderr| std::thread::spawn(move || processors::read_diagnostics(stderr)));
    let status = processors::wait(&mut child, cancel).await;
    child
        .stop_tree()
        .map_err(|error| format!("Cannot stop the OptiFine patcher: {error}"))?;
    let status =
        status.map_err(|error| format!("Cannot wait for the OptiFine patcher: {error}"))?;
    let diagnostics = diagnostics
        .and_then(|thread| thread.join().ok())
        .unwrap_or_default();
    if !cancel.is_pending() {
        Err("Installation cancelled.".into())
    } else if status.success() {
        Ok(())
    } else {
        Err(format!(
            "The OptiFine patcher exited with {:?}: {diagnostics}",
            status.code()
        ))
    }
}

fn installed(path: &Path) -> bool {
    std::fs::read(path).is_ok_and(|bytes| axlauncher_loader::optifine::complete(&bytes))
}

fn publish(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|error| format!("Cannot create {}: {error}", parent.display()))?;
    }
    write_atomic(path, bytes).map_err(|error| format!("Cannot write {}: {error}", path.display()))
}
