// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::collections::{BTreeMap, BTreeSet};
use std::time::{Duration, Instant};

use bevy::ecs::resource::Resource;
use bevy::render::render_resource::{
    CachedPipeline, CachedPipelineState, PipelineCache, PipelineDescriptor,
};
use tracing::{debug, error, info};

/// How long a picture may wait for its pipelines. After that the app gets what there is.
const LONGEST: Duration = Duration::from_secs(2);

/// Follows the pipelines, which are the programs of the graphics card.
///
/// Bevy makes them on other threads, and leaves out what still has none. On a computer that
/// draws with its processor that takes seconds. macOS makes them at once.
#[derive(Debug, Default, Resource)]
pub(crate) struct Pipelines {
    /// Since when a picture is not complete.
    since: Option<Instant>,
    /// The ones that others make, and since when.
    making: BTreeMap<usize, Instant>,
    /// How many pipelines were looked at for mistakes.
    looked_at: usize,
    told: bool,
}

/// Whether everything that Bevy wants to draw can be drawn.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Progress {
    Complete,
    /// Other threads make something, and it is worth waiting for them.
    Making,
    /// Something needs one more round that draws, because its shader comes in there.
    NotBegun,
    /// Something is not ready for a long time.
    Late,
}

impl Progress {
    /// Whether the app wants to see a picture that is drawn now.
    pub(super) const fn is_worth_sending(self) -> bool {
        matches!(self, Self::Complete | Self::Late)
    }
}

impl Pipelines {
    /// Says how far the pipelines are.
    pub(super) fn look(&mut self, cache: &PipelineCache, now: Instant) -> Progress {
        let waiting = cache.waiting_pipelines().count();
        let all: Vec<_> = cache.pipelines().collect();
        let waiting_for = || cache.waiting_pipelines().filter_map(|id| all.get(id));
        let making = waiting_for()
            .filter(|pipeline| matches!(pipeline.state, CachedPipelineState::Creating(_)))
            .count();
        self.note_ready(&all, now);
        let progress = self.judge(waiting, making, now);
        if progress == Progress::Late && !self.told {
            self.told = true;
            let names: Vec<_> = waiting_for()
                .map(|pipeline| name(&pipeline.descriptor))
                .collect();
            info!(waiting, making, ?names, "the pipelines take long");
        }
        progress
    }

    /// Writes down how long each one took that another thread made.
    fn note_ready(&mut self, all: &[&CachedPipeline], now: Instant) {
        let states = all.iter().enumerate();
        let making = states
            .filter(|(_, pipeline)| matches!(pipeline.state, CachedPipelineState::Creating(_)));
        for (id, _) in making.clone() {
            self.making.entry(id).or_insert(now);
        }
        let making: BTreeSet<_> = making.map(|(id, _)| id).collect();
        self.making.retain(|id, since| {
            let is_ready = !making.contains(id);
            if is_ready && let Some(pipeline) = all.get(*id) {
                let name = name(&pipeline.descriptor);
                debug!(name, took = ?now.duration_since(*since), "a pipeline is ready");
            }
            !is_ready
        });
    }

    fn judge(&mut self, waiting: usize, making: usize, now: Instant) -> Progress {
        if waiting == 0 {
            return Progress::Complete;
        }
        let since = *self.since.get_or_insert(now);
        if now.duration_since(since) > LONGEST {
            Progress::Late
        } else if making > 0 {
            Progress::Making
        } else {
            Progress::NotBegun
        }
    }

    /// Notes that a complete picture was drawn.
    pub(super) fn done(&mut self, cache: &PipelineCache, now: Instant) {
        if let Some(since) = self.since.take()
            && self.told
        {
            info!(took = ?now.duration_since(since), "the pipelines are ready");
        }
        self.told = false;
        self.find_mistakes(cache);
    }

    /// Writes down what the driver refused. The view lacks it for ever.
    fn find_mistakes(&mut self, cache: &PipelineCache) {
        for pipeline in cache.pipelines().skip(self.looked_at) {
            self.looked_at = self.looked_at.saturating_add(1);
            debug!(name = name(&pipeline.descriptor), "a new pipeline");
            if let CachedPipelineState::Err(problem) = &pipeline.state {
                error!(name = name(&pipeline.descriptor), %problem, "a pipeline is refused");
            }
        }
    }
}

/// Returns the name that Bevy gives a pipeline. A material of a game is only another shader in
/// the pipeline of Bevy, so this says nothing about the project.
fn name(pipeline: &PipelineDescriptor) -> &str {
    let name = match pipeline {
        PipelineDescriptor::RenderPipelineDescriptor(pipeline) => &pipeline.label,
        PipelineDescriptor::ComputePipelineDescriptor(pipeline) => &pipeline.label,
        PipelineDescriptor::MeshPipelineDescriptor(pipeline) => &pipeline.label,
    };
    name.as_deref().unwrap_or("without a name")
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::{LONGEST, Pipelines, Progress};

    #[test]
    fn a_picture_waits_for_its_pipelines_but_not_for_ever() {
        let start = Instant::now();
        let mut pipelines = Pipelines::default();
        assert_eq!(pipelines.judge(0, 0, start), Progress::Complete);
        assert_eq!(pipelines.judge(3, 2, start), Progress::Making);
        assert_eq!(pipelines.judge(1, 0, start + LONGEST), Progress::NotBegun);
        let later = start + LONGEST + Duration::from_millis(1);
        assert_eq!(pipelines.judge(1, 1, later), Progress::Late);
        assert_eq!(pipelines.judge(0, 0, later), Progress::Complete);
    }
}
