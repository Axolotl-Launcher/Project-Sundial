use super::{
    SeedMap,
    tiles::{Update, Work},
};
use axlauncher_core::desktop::seed_map::{InvalidSlice, Marker, Region, Renderer};
use axlauncher_ui::{AppContext, Context};

impl SeedMap {
    pub(super) fn hold_workers(&mut self) {
        if !self.leases.is_empty() {
            return;
        }
        let acquired = (0..axlauncher_core::desktop::seed_map::LANES).map(Renderer::acquire);
        match acquired.collect::<Result<Vec<_>, _>>() {
            Ok(leases) => self.leases = leases,
            Err(error) => tracing::warn!(?error, "Could not hold the seed map workers"),
        }
    }

    fn next(&mut self, lane: usize) -> Option<Work> {
        let root = self.root.clone()?;
        let world = self.world?;
        let mut work = self.tiles.next(lane, root, world)?;
        work.packs = self.packs.active.clone();
        Some(work)
    }

    pub(super) fn start_lane(&mut self, lane: usize, cx: &mut Context<'_, Self>) {
        let Some(work) = self.next(lane) else {
            return;
        };
        cx.spawn(async move |view, cx| Self::stream(view, cx, lane, work).await)
            .detach();
    }

    fn complete(
        &mut self,
        lane: usize,
        result: Result<(Renderer, Update), InvalidSlice>,
        renderer: &mut Option<Renderer>,
        cx: &mut Context<'_, Self>,
    ) -> Option<Work> {
        let Some((_, key)) = self
            .tiles
            .finish(lane)
            .filter(|(world, _)| self.world == Some(*world) && self.root.is_some())
        else {
            return self.next(lane);
        };
        let raster = result.map(|(ready, tile)| {
            *renderer = Some(ready);
            tile
        });
        self.accept(key, raster, cx);
        self.next(lane)
    }

    fn accept(
        &mut self,
        key: Region,
        result: Result<Update, InvalidSlice>,
        cx: &mut Context<'_, Self>,
    ) {
        match result {
            Ok(Update::Image(tile)) => {
                self.tiles.insert(key, tile, cx);
                self.request_sharp(cx);
                self.request_layouts(cx);
            }
            Ok(Update::Markers(markers)) => self.accept_markers(key, markers, cx),
            Err(error) => {
                self.tiles.stop();
                self.error = Some(error);
            }
        }
        cx.notify();
    }

    fn accept_markers(&mut self, key: Region, markers: Vec<Marker>, cx: &mut Context<'_, Self>) {
        if self.tiles.update_markers(key, markers, cx) {
            self.request_layouts(cx);
        }
    }

    async fn stream(
        view: axlauncher_ui::WeakEntity<SeedMap>,
        cx: &mut axlauncher_ui::AsyncApp,
        lane: usize,
        work: Work,
    ) {
        let mut renderer = None;
        let mut next = Some(work);
        while let Some(job) = next {
            let result = cx.background_spawn(job.run(lane, renderer.take())).await;
            next = view
                .update(cx, |lab, cx| lab.complete(lane, result, &mut renderer, cx))
                .ok()
                .flatten();
        }
    }
}
