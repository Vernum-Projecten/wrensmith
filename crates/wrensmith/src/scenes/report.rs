// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What the list of background work says about a scene that takes long to open or to save (DSK-10).

use std::collections::BTreeMap;
use std::rc::Rc;

use gpui_kit::{Context, SharedString};
use wrensmith_link::message::PathInProject;

use super::open::{OpenScenes, Opened, Saving};
use super::{gone, name, tab, words};
use crate::language::Text;
use crate::messages::{self, Act, Words};
use crate::panels::documents::{Close, Open};
use crate::project::Project;
use crate::work::{Begin, End, Now, Running, Way};

/// The work with the scenes of one project.
#[derive(Default)]
pub(crate) struct Report {
    /// Only one scene opens at a time.
    opens: Option<(PathInProject, Running)>,
    saves: BTreeMap<PathInProject, Running>,
}

impl Report {
    /// Brings the list up to date. Call it when anything of the scenes changed.
    pub(crate) fn follow(&mut self, project: &Project, cx: &mut Context<Project>) {
        self.follow_the_opening(project, cx);
        self.follow_the_saves(project, cx);
    }

    fn follow_the_opening(&mut self, project: &Project, cx: &mut Context<Project>) {
        let now = project.engine().read(cx).opening(cx).cloned();
        if self.opens.as_ref().map(|(scene, _)| scene) == now.as_ref() {
            return;
        }
        if let Some((scene, report)) = self.opens.take() {
            let scenes = project.engine().read(cx).scenes().read(cx);
            let end = opened(scenes, &scene, project, cx);
            report.end(end, cx);
        }
        self.opens = now.map(|scene| {
            let begin = Begin {
                title: about(Text::new("work.scene.opening"), &scene),
                stopped_by_person: about(Text::new("work.scene.stopped_by_person"), &scene),
                stopped: about(Text::new("work.scene.not_opened"), &scene),
                of: Some(project.name()),
                project: Some(cx.entity_id()),
                stop: stops(scene.clone(), cx),
            };
            (scene, Running::begin_unseen(begin, goes_on(true), cx))
        });
    }

    fn follow_the_saves(&mut self, project: &Project, cx: &mut Context<Project>) {
        let scenes = project.engine().read(cx).scenes().clone();
        let over = self.saves.extract_if(.., |scene, _| {
            let how = scenes.read(cx).saving(scene);
            !matches!(how, Some(Saving::IsOnItsWay { .. }))
        });
        for (scene, report) in over.collect::<Vec<_>>() {
            let end = saved(scenes.read(cx), &scene, project, cx);
            report.end(end, cx);
        }
        let goes: Vec<_> = scenes.read(cx).on_their_way().cloned().collect();
        for scene in goes {
            self.saves.entry(scene).or_insert_with_key(|scene| {
                let title = about(Text::new("work.scene.saving"), scene);
                let begin = Begin {
                    title: Rc::clone(&title),
                    stopped_by_person: Rc::clone(&title),
                    stopped: title,
                    of: Some(project.name()),
                    project: Some(cx.entity_id()),
                    stop: Rc::new(|_| {}),
                };
                // A file is saved whole or not at all.
                Running::begin_unseen(begin, goes_on(false), cx)
            });
        }
    }

    /// Says that a person stopped the opening of this scene. It ends with its tab.
    pub(crate) fn stopping(&self, scene: &PathInProject, cx: &mut Context<Project>) {
        if let Some((opens, report)) = &self.opens
            && opens == scene
        {
            report.stopping(cx);
        }
    }
}

fn stops(scene: PathInProject, cx: &Context<Project>) -> Act {
    let project = cx.weak_entity();
    Rc::new(move |cx| {
        // Fails when the window closed in the meantime.
        drop(project.update(cx, |project, cx| {
            project.stop_opening(&scene, Close { tab: tab(&scene) }, cx);
        }));
    })
}

fn opened(
    scenes: &OpenScenes,
    scene: &PathInProject,
    project: &Project,
    cx: &Context<Project>,
) -> End {
    let why: Words = match scenes.get(scene) {
        Some(Opened::IsOpen(_)) => {
            return End::Done {
                title: about(Text::new("work.scene.opened"), scene),
            };
        }
        Some(Opened::Refused(why)) => {
            let why = why.clone();
            Rc::new(move || words::refusal(&why))
        }
        Some(Opened::TookTooLong) => messages::words(Text::new("scene.too_long.text")),
        Some(Opened::Opens) | None => return End::Stopped,
    };
    failed(Text::new("work.scene.not_opened"), scene, why, project, cx)
}

fn saved(
    scenes: &OpenScenes,
    scene: &PathInProject,
    project: &Project,
    cx: &Context<Project>,
) -> End {
    match scenes.saving(scene) {
        Some(Saving::Worked { .. }) => End::Done {
            title: about(Text::new("work.scene.saved"), scene),
        },
        Some(Saving::Failed(why)) => {
            let why = gone::reason(why);
            let why = Rc::new(move || why.clone());
            failed(Text::new("work.scene.not_saved"), scene, why, project, cx)
        }
        Some(Saving::IsOnItsWay { .. }) | None => End::Stopped,
    }
}

fn failed(
    title: Text,
    scene: &PathInProject,
    why: Words,
    project: &Project,
    cx: &Context<Project>,
) -> End {
    let open = Open { tab: tab(scene) };
    End::Failed {
        title: about(title, scene),
        why,
        way: Way::to(Text::new("work.show"), project.shows(open, cx)),
    }
}

fn goes_on(can_stop: bool) -> Now {
    Now {
        // The title says it all.
        step: Rc::new(SharedString::default),
        percent: None,
        can_stop,
    }
}

fn about(text: Text, scene: &PathInProject) -> Words {
    let name = name(scene);
    Rc::new(move || text.with(&[("name", &name)]))
}

#[cfg(test)]
mod tests {
    use gpui_kit::{AppContext, Task, TestAppContext};
    use wrensmith_project::ProjectRoot;

    use crate::process::tests::start_app;
    use crate::project::Project;
    use crate::scenes::open::tests::save_goes;
    use crate::scenes::open::{NotSaved, Saving};
    use crate::work::{self, LATE};

    /// Returns each line of the list, and whether a person can stop it.
    fn lines(cx: &mut TestAppContext) -> Vec<(String, bool)> {
        cx.update(|cx| {
            let work = work::the(cx).read(cx);
            let running = work.running().map(|job| {
                let job = job.read(cx);
                ((job.begin().title)().to_string(), job.now().can_stop)
            });
            let finished = work.finished();
            let finished = finished.map(|one| ((one.title)().to_string(), false));
            running.chain(finished).collect()
        })
    }

    #[gpui_kit::test]
    fn a_save_that_takes_long_stands_in_the_list_without_a_stop(cx: &mut TestAppContext) {
        let around = tempfile::tempdir().unwrap();
        start_app(around.path(), cx);
        let root = ProjectRoot::open(around.path()).unwrap();
        let project = cx.update(|cx| cx.new(|cx| Project::new(root, cx)));
        let scenes =
            project.read_with(cx, |project, cx| project.engine().read(cx).scenes().clone());
        let goes = || Saving::IsOnItsWay {
            _task: Task::ready(()),
        };
        let about_herd = |cx: &mut TestAppContext| {
            let mut all = lines(cx);
            all.retain(|(title, _)| title.contains("herd.bsn"));
            all
        };
        let line = |title: &str| (title.to_owned(), false);

        save_goes(&scenes, "herd.bsn", goes(), cx);
        save_goes(&scenes, "herd.bsn", Saving::Worked { revision: 1 }, cx);
        cx.executor().advance_clock(LATE);
        cx.run_until_parked();
        assert_eq!(about_herd(cx), [], "it was done at once");

        save_goes(&scenes, "herd.bsn", goes(), cx);
        cx.executor().advance_clock(LATE);
        cx.run_until_parked();
        assert_eq!(about_herd(cx), [line("Saving herd.bsn")]);
        save_goes(&scenes, "herd.bsn", Saving::Worked { revision: 1 }, cx);
        assert_eq!(about_herd(cx), [line("herd.bsn is saved")]);

        save_goes(&scenes, "herd.bsn", goes(), cx);
        cx.executor().advance_clock(LATE);
        cx.run_until_parked();
        save_goes(
            &scenes,
            "herd.bsn",
            Saving::Failed(NotSaved::TookTooLong),
            cx,
        );
        let all = [line("herd.bsn was not saved"), line("herd.bsn is saved")];
        assert_eq!(about_herd(cx), all);
    }
}
