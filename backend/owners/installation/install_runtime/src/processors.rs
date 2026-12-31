// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::ffi::OsString;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};
use std::time::Duration;

use axlauncher_launch::classpath;
use axlauncher_launch::contained::ContainedChild;
use axlauncher_launch::rules::Target;
use axlauncher_launch::version::{Processor, Version};
use axlauncher_storage::{GameDir, sanitize_child_environment};
use axlauncher_worker::Cancellation;

use axlauncher_install::processors::{Output, ProcessorError, ProcessorFiles};

const MANIFEST: &str = "META-INF/MANIFEST.MF";

const MAIN_CLASS: &str = "Main-Class:";

struct Step {
    main_class: String,
    classpath: OsString,
    args: Vec<OsString>,
    outputs: Vec<Output>,
}

pub(crate) struct ProcessorSource<'a> {
    pub(crate) minecraft: &'a str,
    pub(crate) client: Option<&'a Path>,
}

fn plan(
    game: &GameDir,
    source: &ProcessorSource<'_>,
    version: &Version,
    target: &Target,
) -> Result<Vec<Step>, ProcessorError> {
    let files = ProcessorFiles::new(game, version, source.minecraft, source.client);
    let mut steps = Vec::new();
    for processor in &version.processors {
        if !ProcessorFiles::applies(processor) {
            continue;
        }
        let tool = files.library(&processor.jar)?;
        steps.push(Step {
            main_class: read_main_class(&tool)?,
            classpath: processor_classpath(&files, &tool, processor, target)?,
            args: files.arguments(processor)?,
            outputs: files.outputs(processor)?,
        });
    }
    Ok(steps)
}

pub(crate) async fn run(
    java: &Path,
    game: &GameDir,
    source: ProcessorSource<'_>,
    version: &Version,
    target: &Target,
    retry: bool,
    cancel: &Cancellation,
) -> Result<(), ProcessorError> {
    for step in plan(game, &source, version, target)? {
        if !cancel.is_pending() {
            return Err(ProcessorError::Cancelled);
        }
        if !step.outputs.is_empty() && step.outputs.iter().all(|output| output.current(retry)) {
            continue;
        }
        withdraw_stale_outputs(&step, game, retry)?;
        execute(java, game.root(), &step, cancel).await?;
        for output in &step.outputs {
            output.verify()?;
        }
    }
    Ok(())
}

fn withdraw_stale_outputs(step: &Step, game: &GameDir, retry: bool) -> Result<(), ProcessorError> {
    if !retry {
        return Ok(());
    }
    for output in &step.outputs {
        if output.current(true) {
            continue;
        }
        output.withdraw(game)?;
    }
    Ok(())
}

async fn execute(
    java: &Path,
    working_directory: &Path,
    step: &Step,
    cancel: &Cancellation,
) -> Result<(), ProcessorError> {
    let mut command = Command::new(java);
    #[cfg(windows)]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        use std::os::windows::process::CommandExt;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    sanitize_child_environment(&mut command)
        .current_dir(working_directory)
        .arg("-cp")
        .arg(&step.classpath)
        .arg(&step.main_class)
        .args(&step.args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    let spawn_error = |source| ProcessorError::Spawn {
        program: java.to_path_buf(),
        source,
    };
    let mut child = ContainedChild::spawn(command).map_err(spawn_error)?;
    let diagnostics = child
        .take_stderr()
        .map(|stderr| std::thread::spawn(move || read_diagnostics(stderr)));
    let status = wait(&mut child, cancel).await;
    child.stop_tree().map_err(spawn_error)?;
    let status = status.map_err(spawn_error)?;
    let diagnostics = diagnostics
        .and_then(|thread| thread.join().ok())
        .unwrap_or_default();
    if !cancel.is_pending() {
        Err(ProcessorError::Cancelled)
    } else if status.success() {
        Ok(())
    } else {
        Err(ProcessorError::Failed {
            coordinate: step.main_class.clone(),
            code: status.code(),
            diagnostics,
        })
    }
}

// no-trace: lightweight value or path helper owned by the traced caller
pub(crate) fn read_diagnostics(mut stderr: impl Read) -> String {
    const MAX_ERROR_BYTES: usize = 4096;
    let mut buffer = [0; MAX_ERROR_BYTES];
    let mut bytes = Vec::new();
    while let Ok(count @ 1..) = stderr.read(&mut buffer) {
        let retained = count.min(MAX_ERROR_BYTES - bytes.len());
        bytes.extend_from_slice(&buffer[..retained]);
    }
    String::from_utf8_lossy(&bytes).trim().to_owned()
}

// no-trace: lightweight value or path helper owned by the traced caller
pub(crate) async fn wait(
    child: &mut ContainedChild,
    cancel: &Cancellation,
) -> std::io::Result<ExitStatus> {
    const POLL_INTERVAL: Duration = Duration::from_millis(20);
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(status);
        }
        if !cancel.is_pending() {
            child.stop_tree()?;
            continue;
        }
        tokio::select! {
            () = tokio::time::sleep(POLL_INTERVAL) => (),
            () = cancel.cancelled() => (),
        }
    }
}

fn processor_classpath(
    files: &ProcessorFiles<'_>,
    tool: &Path,
    processor: &Processor,
    target: &Target,
) -> Result<OsString, ProcessorError> {
    let mut entries: Vec<PathBuf> = Vec::with_capacity(processor.classpath.len() + 1);
    for coordinate in &processor.classpath {
        entries.push(files.library(coordinate)?);
    }
    append_missing_tool_jar(&mut entries, tool);

    let separator = classpath::separator(&target.os).to_string();
    Ok(entries
        .iter()
        .map(|entry| entry.as_os_str())
        .collect::<Vec<_>>()
        .join(std::ffi::OsStr::new(&separator)))
}

#[axlauncher_attributes::compat(
    reason = "Append processor tool JAR when omitted from older Forge installer processor classpaths",
    remove_when = "All supported Forge installer profiles include the tool JAR in processor classpath"
)]
fn append_missing_tool_jar(entries: &mut Vec<PathBuf>, tool: &Path) {
    if !entries.iter().any(|entry| entry == tool) {
        entries.push(tool.to_path_buf());
    }
}

fn read_main_class(jar: &Path) -> Result<String, ProcessorError> {
    let unreadable = |reason: String| ProcessorError::ToolUnreadable {
        path: jar.to_path_buf(),
        reason,
    };

    let file = std::fs::File::open(jar).map_err(|error| unreadable(error.to_string()))?;
    let mut archive =
        zip::ZipArchive::new(file).map_err(|error| unreadable(format!("not a jar: {error}")))?;
    let mut manifest = archive
        .by_name(MANIFEST)
        .map_err(|_| unreadable(format!("no {MANIFEST}")))?;
    let mut text = String::new();
    std::io::Read::read_to_string(&mut manifest, &mut text)
        .map_err(|error| unreadable(error.to_string()))?;

    for line in text.lines() {
        let Some(class) = line.trim().strip_prefix(MAIN_CLASS).map(str::trim) else {
            continue;
        };
        if !class.is_empty() {
            return Ok(class.to_string());
        }
    }
    Err(unreadable(format!("{MANIFEST} names no main class")))
}

#[cfg(test)]
#[path = "../../../../../tests/backend/owners/installation/install_runtime/src/processors.rs"]
mod tests;
