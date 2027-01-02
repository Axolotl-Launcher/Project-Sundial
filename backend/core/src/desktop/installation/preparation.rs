use std::time::Instant;

use axlauncher_event::EventMetadata;
use axlauncher_observability::{Metrics, TraceContext, metric, operation_span};

use crate::desktop::loader_support;

use super::{
    DataDir, DownloadOptions, InstallCancellation, InstallStages, InstallTarget, Progress,
    TaskStages, java, session,
};

pub(in crate::desktop) trait PreparationStage {
    fn configure_stage(
        &self,
        data: &DataDir,
        command: session::Command,
    ) -> Result<session::Command, String>;
}

impl InstallTarget {
    // no-trace: projects a game into an install target; installation owns the operation span.
    pub fn for_game(game: &super::Game) -> Option<Self> {
        Self::build(game, false)
    }

    pub(super) fn build(game: &super::Game, with_adjuncts: bool) -> Option<Self> {
        if game.is_runtime_isolated() {
            return None;
        }
        let game_version = game.minecraft.clone();
        let loader = primary_loader(game)?;
        let target = session::Target::new(game_version, loader);
        if !with_adjuncts {
            return Some(Self(target, None));
        }
        let adjuncts = adjunct_loaders(game, loader_kind(&target))?;
        Some(Self(target.with_adjuncts(adjuncts), None))
    }
}

fn loader_kind(target: &session::Target) -> Option<super::LoaderKind> {
    target.loader().map(|(kind, _)| kind)
}

fn primary_loader(game: &super::Game) -> Option<Option<(super::LoaderKind, Option<String>)>> {
    if game.is_vanilla() {
        return Some(None);
    }
    let loader = game.loader.as_ref()?;
    let kind = super::LoaderKind::parse(&loader.kind)?;
    if !crate::desktop::loader_support::loader_availability(kind).is_available() {
        return None;
    }
    let version = loader
        .version
        .as_deref()
        .map(str::trim)
        .filter(|version| !version.is_empty())
        .map(str::to_owned);
    Some(Some((kind, version)))
}

fn adjunct_loaders(
    game: &super::Game,
    primary: Option<super::LoaderKind>,
) -> Option<Vec<axlauncher_spi::AdjunctLoader>> {
    let mut loaders = Vec::new();
    for adjunct in game.adjuncts() {
        let Some(kind) = super::LoaderKind::parse(&adjunct.kind) else {
            continue;
        };
        let supported = loader_support::is_adjunct(kind)
            && primary.is_some_and(|primary| loader_support::supports_adjunct(primary, kind));
        if !supported {
            return None;
        }
        loaders.push(axlauncher_spi::AdjunctLoader {
            kind,
            version: adjunct.version.clone(),
        });
    }
    Some(loaders)
}

pub(in crate::desktop) struct Preparation<'a> {
    pub data: &'a DataDir,
    pub target: InstallTarget,
    pub options: DownloadOptions,
    pub cause: &'a EventMetadata,
    pub cancellation: InstallCancellation,
    pub stage: Option<&'a dyn PreparationStage>,
    pub task: &'a TaskStages,
}

pub(in crate::desktop) fn prepare_shared(
    preparation: Preparation<'_>,
    report: impl FnMut(Progress),
) -> Result<String, String> {
    let Preparation {
        data,
        target,
        options,
        cause,
        cancellation,
        stage,
        task,
    } = preparation;
    let workspace = super::lock_active_workspace(data)?;
    let tracking = InstallStages::new(task.clone());
    let trace = TraceContext::from_parts(
        cause.trace.trace_id,
        cause.trace.span_id,
        cause.trace.parent_span_id,
    );
    let _span = operation_span("install", trace).entered();
    let started = Instant::now();
    let metrics = Metrics::global();
    metrics.counter(metric::INSTALL_STARTED).inc();
    let command = session::Command::new(
        target.0,
        options.network(task.drivers())?,
        axlauncher_download_spi::DEFAULT_CONCURRENCY,
        java::install_snapshot(data),
    )
    .with_workspace_lock(workspace.as_ref())?;
    let command = match stage {
        Some(stage) => stage.configure_stage(data, command),
        None => Ok(command),
    };
    let result = command.and_then(|command| {
        run_preparation(
            data,
            command,
            options,
            trace,
            cancellation.clone(),
            (&tracking, task),
            report,
        )
    });
    let (result, completed) = preparation_outcome(result, &cancellation, &tracking);
    metrics.counter(completed).inc();
    metrics
        .histogram(metric::INSTALL_DURATION)
        .observe(started.elapsed());
    result
}

fn run_preparation(
    data: &DataDir,
    command: session::Command,
    options: DownloadOptions,
    trace: TraceContext,
    cancellation: InstallCancellation,
    (tracking, task): (&InstallStages, &TaskStages),
    mut report: impl FnMut(Progress),
) -> Result<String, String> {
    let _span = operation_span("install.session", trace).entered();
    crate::desktop::system_access::check_install()?;
    crate::desktop::on_current_runtime(session::install(
        data,
        command,
        || Ok(task.stage(tracking.active()?).downloader(&options)),
        cancellation,
        |path, major| java::register_provisioned(data, &path, major),
        |update| {
            tracking.update(&update);
            report_update(update, &mut report);
        },
    ))
    .map_err(|error| error.to_string())?
}

fn report_update(update: session::Update, report: &mut impl FnMut(Progress)) {
    if let session::Update::Progress(progress) = update {
        report(progress);
    }
}

fn preparation_outcome(
    result: Result<String, String>,
    cancellation: &InstallCancellation,
    tracking: &InstallStages,
) -> (Result<String, String>, &'static str) {
    if cancellation.is_cancelled() {
        (
            Err("Installation cancelled.".into()),
            metric::INSTALL_CANCELLED,
        )
    } else if result.is_ok() {
        tracking.done();
        (result, metric::INSTALL_READY)
    } else {
        tracking.fail();
        (result, metric::INSTALL_FAILED)
    }
}

#[cfg(test)]
#[path = "../../../../../tests/backend/core/src/desktop/installation/preparation.rs"]
mod tests;
