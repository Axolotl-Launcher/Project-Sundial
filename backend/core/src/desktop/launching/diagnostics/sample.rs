// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::{Redactor, RunReport, build};
use axlauncher_mod_metadata::{Loader, ModManifest};
use axlauncher_spi::game::{
    ConsoleRecord, CrashKind, ExitStatusFacts, GameTermination, RunArtifacts, StartupFailure,
    Stream,
};

#[derive(Clone, Copy, Debug)]
pub enum CrashSample {
    IncompatibleMods,
    Multiple,
    Possible,
    Unknown,
    Silent,
    FabricDependencies,
    ForgeDependencies,
    DuplicateMods,
    Mixin,
    MixinTweaker,
    OutOfMemory,
    HeapReservation,
    JavaVersion,
    JavaModuleAccess,
    OpenJ9,
    MissingMainClass,
    ForgeInstallation,
    GraphicsDriver,
    OpenGl,
    SignerMismatch,
    Block,
    Entity,
    Manual,
}

enum Source {
    Loader(&'static str),
    Jvm(&'static str),
    Report(&'static str),
    Native,
    Possible,
    Silent,
}

impl CrashSample {
    fn source(self) -> Source {
        use Source::{Jvm, Loader, Report};
        match self {
            Self::IncompatibleMods => Loader(
                "Incompatible mods found!\nnet.fabricmc.loader.impl.FormattedException: Some of your mods are incompatible with the game or each other!\n  - Replace mod 'Fabric Language Kotlin' (fabric-language-kotlin) with a compatible version.",
            ),
            Self::Multiple => Loader(
                "Incompatible mods found!\n  - Mod 'Example' (example) requires version 2 of mod 'Example API' (example-api), but only version 1 is present.",
            ),
            Self::Possible => Source::Possible,
            Self::Silent => Source::Silent,
            Self::Unknown => Report("example.UnknownException: Unexpected failure"),
            Self::FabricDependencies => Loader(
                "net.fabricmc.loader.discovery.ModResolutionException: Required mod 'example-api' is missing",
            ),
            Self::ForgeDependencies => Loader(
                "Missing or unsupported mandatory dependencies:\nMod ID: 'example_api', Requested by: 'example'",
            ),
            Self::DuplicateMods => Loader("Found duplicate mods: example-1.jar, example-2.jar"),
            Self::Mixin => Report(
                "org.spongepowered.asm.mixin.throwables.MixinApplyError: example.mixins.json",
            ),
            Self::MixinTweaker => Report(
                "java.lang.ClassNotFoundException: org.spongepowered.asm.launch.MixinTweaker",
            ),
            Self::OutOfMemory => Report("java.lang.OutOfMemoryError: Java heap space"),
            Self::HeapReservation => {
                Jvm("Could not reserve enough space for 8388608KB object heap")
            }
            Self::JavaVersion => {
                Jvm("java.lang.UnsupportedClassVersionError: class file version 65.0")
            }
            Self::JavaModuleAccess => Report(
                "java.lang.reflect.InaccessibleObjectException: module java.base does not open java.lang",
            ),
            Self::OpenJ9 => Jvm("OpenJ9 VM initialization failed"),
            Self::MissingMainClass => {
                Jvm("Error: Could not find or load main class net.minecraft.client.main.Main")
            }
            Self::ForgeInstallation => Jvm("Cannot find launch target fmlclient"),
            Self::GraphicsDriver => Source::Native,
            Self::OpenGl => Report(
                "java.lang.IllegalStateException: The driver does not appear to support OpenGL",
            ),
            Self::SignerMismatch => {
                Report("java.lang.SecurityException: signer information does not match")
            }
            Self::Block => Report(
                "java.lang.RuntimeException: Ticking block entity\nBlock location: World: (4,64,8)",
            ),
            Self::Entity => Report(
                "java.lang.RuntimeException: Ticking entity\nEntity's Exact location: 4.00, 64.00, 8.00",
            ),
            Self::Manual => Report("java.lang.Throwable: Manually triggered debug crash"),
        }
    }

    // no-trace: dev-only in-memory samples use the launch analyzer without recording a launch.
    pub fn report(self) -> Result<(RunReport, ExitStatusFacts), String> {
        let mut logs = RunArtifacts {
            console: Vec::new(),
            crash_report: None,
            jvm_fatal_error: None,
            latest_log: None,
            debug_log: None,
            started: std::time::UNIX_EPOCH,
        };
        let termination = self.source().populate(&mut logs);
        let ready = matches!(termination, GameTermination::Crashed(_));
        let exit = ExitStatusFacts {
            code: Some(if ready { -1 } else { 1 }),
            signal: None,
        };
        let mods = ["fabric-language-kotlin", "example", "example-api"].map(|id| ModManifest {
            loader: Loader::Fabric,
            id: id.to_owned(),
            version: None,
            name: None,
            mixin_configs: Vec::new(),
        });
        let report = RunReport {
            analysis: build::analyze(&logs, &mods, termination, exit, ready),
            termination,
            console_log: std::path::PathBuf::new(),
            version: "1.21.8".into(),
            entries: build::log_entries(&logs),
            redactor: Redactor::new().map_err(|error| error.to_string())?,
            notices: Vec::new(),
        };
        Ok((report, exit))
    }
}

impl Source {
    fn populate(self, logs: &mut RunArtifacts) -> GameTermination {
        use GameTermination::{Crashed, StartupFailed};
        match self {
            Self::Loader(text) => {
                logs.console.push(record(
                    Stream::Stdout,
                    Some("INFO"),
                    "Loading Minecraft 1.21.8",
                ));
                logs.console
                    .push(record(Stream::Stdout, Some("ERROR"), text));
                StartupFailed(StartupFailure::ExitedBeforeReady)
            }
            Self::Jvm(text) => {
                logs.console.push(record(Stream::Stderr, None, text));
                StartupFailed(StartupFailure::JvmInit)
            }
            Self::Report(text) => {
                logs.crash_report = Some(format!(
                    "---- Minecraft Crash Report ----\nDescription: Unexpected error\n{text}"
                ));
                Crashed(CrashKind::Report)
            }
            Self::Native => {
                logs.jvm_fatal_error = Some("# A fatal error has been detected\n# Problematic frame:\n# C  [nvoglv64.dll+0x123]".into());
                Crashed(CrashKind::Native)
            }
            Self::Possible => {
                logs.latest_log = Some(
                    "[12:00:00] [Render thread/ERROR]: java.lang.OutOfMemoryError: Java heap space"
                        .into(),
                );
                Crashed(CrashKind::AbnormalExit)
            }
            Self::Silent => StartupFailed(StartupFailure::ExitedBeforeReady),
        }
    }
}

fn record(stream: Stream, level: Option<&str>, text: &str) -> ConsoleRecord {
    ConsoleRecord {
        stream,
        level: level.map(str::to_owned),
        logger: None,
        thread: None,
        text: text.to_owned(),
    }
}
