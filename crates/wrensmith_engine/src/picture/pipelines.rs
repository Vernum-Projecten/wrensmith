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
    scene: Wait,
    /// Those that only the samples of the tools asked for, see `show/sample.rs`.
    samples: Wait,
    /// Whether the samples are drawn now.
    draws_samples: bool,
    of_samples: BTreeSet<usize>,
    /// How many pipelines were sorted into the two kinds.
    sorted: usize,
    /// The ones that others make, and since when.
    making: BTreeMap<usize, Instant>,
    /// How many pipelines were looked at for mistakes.
    looked_at: usize,
    told: bool,
}

/// How long a picture waits for one kind of pipelines.
#[derive(Debug, Default)]
struct Wait {
    /// Since when it is not complete.
    since: Option<Instant>,
}

impl Wait {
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
}

/// How far the pipelines are, and whether only those of the samples are missing.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct Look {
    pub(super) progress: Progress,
    pub(super) only_samples: bool,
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
    /// Notes whether the pipelines that Bevy asks for from now on belong to the samples.
    pub(super) const fn draw_samples(&mut self, draws: bool) {
        self.draws_samples = draws;
    }

    /// Sorts the new pipelines. Call it before each [`Self::draw_samples`]. Bevy only adds to the list.
    pub(super) fn sort(&mut self, all: usize) {
        if self.draws_samples {
            self.of_samples.extend(self.sorted..all);
        }
        self.sorted = all;
    }

    /// Says how far the pipelines are.
    pub(super) fn look(&mut self, cache: &PipelineCache, now: Instant) -> Look {
        let all: Vec<_> = cache.pipelines().collect();
        self.sort(all.len());
        let waiting: Vec<(usize, bool)> = cache
            .waiting_pipelines()
            .filter_map(|id| Some((id, &all.get(id)?.state)))
            .map(|(id, state)| (id, matches!(state, CachedPipelineState::Creating(_))))
            .collect();
        self.note_ready(&all, now);
        let look = self.judge(&waiting, now);
        if look.progress == Progress::Late && !self.told {
            self.told = true;
            let names: Vec<_> = waiting
                .iter()
                .filter_map(|(id, _)| all.get(*id))
                .map(|pipeline| name(&pipeline.descriptor))
                .collect();
            info!(?names, look.only_samples, "the pipelines take long");
        }
        look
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

    /// Judges the pipelines that wait, each with whether another thread makes it.
    fn judge(&mut self, waiting: &[(usize, bool)], now: Instant) -> Look {
        let (samples, scene): (Vec<_>, Vec<_>) = waiting
            .iter()
            .partition(|(id, _)| self.of_samples.contains(id));
        let making = |of: &[(usize, bool)]| of.iter().filter(|(_, makes)| *makes).count();
        let of_scene = self.scene.judge(scene.len(), making(&scene), now);
        let of_samples = self.samples.judge(samples.len(), making(&samples), now);
        let only_samples = scene.is_empty() && !samples.is_empty();
        Look {
            progress: if only_samples { of_samples } else { of_scene },
            only_samples,
        }
    }

    /// Notes that the scene was drawn whole. The samples may still wait.
    pub(super) const fn scene_done(&mut self) {
        self.scene.since = None;
    }

    /// Notes that a complete picture was drawn.
    pub(super) fn done(&mut self, cache: &PipelineCache, now: Instant) {
        let since = self.scene.since.take();
        let since = self.samples.since.take().into_iter().chain(since).min();
        if let Some(since) = since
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
        let mut judge = |waiting: &[_], now| pipelines.judge(waiting, now).progress;
        assert_eq!(judge(&[], start), Progress::Complete);
        assert_eq!(
            judge(&[(0, true), (1, true), (2, false)], start),
            Progress::Making
        );
        assert_eq!(judge(&[(0, false)], start + LONGEST), Progress::NotBegun);
        let later = start + LONGEST + Duration::from_millis(1);
        assert_eq!(judge(&[(0, true)], later), Progress::Late);
        assert_eq!(judge(&[], later), Progress::Complete);
    }

    /// An edit shows at once while Bevy still makes what the tools need later.
    #[test]
    fn the_scene_never_waits_for_the_samples() {
        let start = Instant::now();
        let mut pipelines = Pipelines::default();
        pipelines.sort(2);
        pipelines.draw_samples(true);
        pipelines.sort(4);
        // The scene changes, so the samples stop. What was begun for them is still made.
        pipelines.draw_samples(false);
        pipelines.sort(5);
        let mut judge = |waiting: &[_], now| {
            let look = pipelines.judge(waiting, now);
            (look.progress, look.only_samples)
        };
        let of_samples = [(2, true), (3, false)];
        assert_eq!(judge(&of_samples, start), (Progress::Making, true));
        let later = start + LONGEST + Duration::from_millis(1);
        assert_eq!(judge(&of_samples, later), (Progress::Late, true));
        // A new one of the scene gets its whole time.
        let both = [(2, true), (4, true)];
        assert_eq!(judge(&both, later), (Progress::Making, false));
        assert_eq!(judge(&both, later + LONGEST * 2), (Progress::Late, false));
        assert_eq!(judge(&[], later), (Progress::Complete, false));
    }
}
