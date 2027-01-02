// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What the list of background work says about a scene that takes long to open or to save (DSK-10).

use std::rc::Rc;

use async_channel::Sender;
use gpui_kit::{App, Context, Entity, SharedString, WeakEntity};
use wrensmith_link::message::PathInProject;

use super::open::{OpenScenes, Opened, Saves};
use super::reasons::in_the_question;
use super::{gone, name, tab, words};
use crate::language::Text;
use crate::messages::{self, Act, Topic, Words};
use crate::panels::documents::{Close, Open};
use crate::project::Project;
use crate::work::{Begin, End, Now, Running, Way};

/// The scene that one project opens.
#[derive(Default)]
pub(crate) struct Report {
    /// Only one scene opens at a time.
    opens: Option<(PathInProject, Running)>,
}

impl Report {
    /// Brings the list up to date. Call it when anything of the scenes changed.
    pub(crate) fn follow(&mut self, project: &Project, cx: &mut Context<Project>) {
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

    /// Says that a person stopped the opening of this scene. It ends with its tab.
    pub(crate) fn stopping(&self, scene: &PathInProject, cx: &mut Context<Project>) {
        if let Some((opens, report)) = &self.opens
            && opens == scene
        {
            report.stopping(cx);
        }
    }
}

/// Puts a save in the list until its answer comes. It goes on without its tab, its project and its window.
pub(crate) fn follow_a_save(project: &Project, save: &Saves, cx: &mut Context<Project>) {
    let scene = save.scene.clone();
    let title = about(Text::new("work.scene.saving"), &scene);
    let begin = Begin {
        title: Rc::clone(&title),
        stopped_by_person: Rc::clone(&title),
        stopped: title,
        of: Some(project.name()),
        project: Some(cx.entity_id()),
        stop: Rc::new(|_| {}),
    };
    // A file is saved whole or not at all.
    let report = Running::begin_unseen(begin, goes_on(false), cx);
    let (answer, shows) = (save.answer.clone(), shows(&scene, project, cx));
    cx.spawn(async move |_, cx| {
        // Nobody answers any more when the app ends.
        let Ok(saved) = answer.recv().await else {
            return;
        };
        let end = match saved {
            Ok(()) => {
                // The game can show it now.
                cx.update(|cx| messages::withdraw(Topic::GameWaits, cx));
                End::Done {
                    title: about(Text::new("work.scene.saved"), &scene),
                }
            }
            Err(why) => End::Failed {
                title: about(Text::new("work.scene.not_saved"), &scene),
                why: Rc::new(move || gone::reason(&why)),
                way: shows,
            },
        };
        cx.update(|cx| report.end(end, cx));
    })
    .detach();
}

/// An edit that first writes a file into the game. Until then nothing in the window changes.
///
/// What writes such a file asks for one of these, so that no place forgets it. Dropping it says that nothing changes.
pub(crate) struct Change {
    report: Running,
    scene: PathInProject,
    shows: Way,
    scenes: WeakEntity<OpenScenes>,
    /// What closes the scene waits for this.
    _until: Sender<()>,
}

/// What a person changes, for the words about it.
#[derive(Clone, Copy)]
pub(crate) enum Changes {
    Colour,
    Thing,
    Component,
    /// A file that a value names.
    File,
    /// What a button repairs, such as a thing without a shape.
    Repair,
}

impl Change {
    /// Puts it in the list when it takes long, and lets nothing close without it.
    pub(crate) fn begin(
        project: &Entity<Project>,
        scene: &PathInProject,
        what: Changes,
        cx: &mut App,
    ) -> Self {
        project.update(cx, |project, cx| {
            let scenes = project.engine().read(cx).scenes().clone();
            let sentence = match what {
                Changes::Colour => Text::new("unsaved.coming.colour"),
                Changes::Thing => Text::new("unsaved.coming.thing"),
                Changes::Component => Text::new("unsaved.coming.component"),
                Changes::File => Text::new("unsaved.coming.file"),
                Changes::Repair => Text::new("unsaved.coming.repair"),
            };
            let sentence = about(sentence, scene)();
            let until = scenes.update(cx, |scenes, _| scenes.comes_later(scene.clone(), sentence));
            let not_changed = about(Text::new("work.scene.not_changed"), scene);
            let begin = Begin {
                title: about(Text::new("work.scene.changing"), scene),
                stopped_by_person: Rc::clone(&not_changed),
                stopped: not_changed,
                of: Some(project.name()),
                project: Some(cx.entity_id()),
                stop: Rc::new(|_| {}),
            };
            Self {
                // A file is written whole or not at all.
                report: Running::begin_unseen(begin, goes_on(false), cx),
                scene: scene.clone(),
                shows: shows(scene, project, cx),
                scenes: scenes.downgrade(),
                _until: until,
            }
        })
    }

    /// Says how it went, with the reason when it did not work.
    pub(crate) fn end(self, went: Result<(), SharedString>, cx: &mut App) {
        if let Err(why) = &went {
            let why = in_the_question(why);
            let scene = self.scene.clone();
            let told = self
                .scenes
                .update(cx, |scenes, _| scenes.did_not_take(scene, why));
            // Fails when the window closed in the meantime.
            drop(told);
        }
        let end = match went {
            Ok(()) => End::Done {
                title: about(Text::new("work.scene.changed"), &self.scene),
            },
            Err(why) => End::Failed {
                title: about(Text::new("work.scene.not_changed"), &self.scene),
                why: Rc::new(move || why.clone()),
                way: self.shows,
            },
        };
        self.report.end(end, cx);
    }
}

/// Leads to the tab of a scene.
fn shows(scene: &PathInProject, project: &Project, cx: &Context<Project>) -> Way {
    let open = Open { tab: tab(scene) };
    Way::to(Text::new("work.show"), project.shows(open, cx))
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
    End::Failed {
        title: about(Text::new("work.scene.not_opened"), scene),
        why,
        way: shows(scene, project, cx),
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
    use gpui_kit::{AppContext, TestAppContext};
    use wrensmith_project::ProjectRoot;

    use crate::process::tests::start_app;
    use crate::project::Project;
    use crate::scenes::open::tests::{path, save};
    use crate::scenes::open::{NotSaved, OpenScenes};
    use crate::work::{self, LATE};

    /// Returns each line about the scene, and whether a person can stop it.
    fn lines(cx: &mut TestAppContext) -> Vec<(String, bool)> {
        cx.run_until_parked();
        cx.update(|cx| {
            let work = work::the(cx).read(cx);
            let running = work.running().map(|job| {
                let job = job.read(cx);
                ((job.begin().title)().to_string(), job.now().can_stop)
            });
            let finished = work.finished();
            let finished = finished.map(|one| ((one.title)().to_string(), false));
            let all = running.chain(finished);
            all.filter(|(title, _)| title.contains("herd.bsn"))
                .collect()
        })
    }

    #[gpui_kit::test]
    fn a_save_that_takes_long_stays_in_the_list_until_its_answer(cx: &mut TestAppContext) {
        let around = tempfile::tempdir().unwrap();
        start_app(around.path(), cx);
        let root = ProjectRoot::open(around.path()).unwrap();
        let project = cx.update(|cx| cx.new(|cx| Project::new(root, cx)));
        let scenes =
            project.read_with(cx, |project, cx| project.engine().read(cx).scenes().clone());
        let line = |title: &str| (title.to_owned(), false);
        let wait = |cx: &mut TestAppContext| {
            cx.run_until_parked();
            cx.executor().advance_clock(LATE);
        };

        let answer = save(&scenes, "herd.bsn", cx);
        answer.try_send(Ok(())).unwrap();
        wait(cx);
        assert_eq!(lines(cx), [], "it was done at once");

        // The tab closes before the answer.
        let answer = save(&scenes, "herd.bsn", cx);
        wait(cx);
        scenes.update(cx, |scenes, cx| scenes.close(&path("herd.bsn"), cx));
        assert_eq!(lines(cx), [line("Saving herd.bsn")]);
        answer.try_send(Ok(())).unwrap();
        assert_eq!(lines(cx), [line("herd.bsn is saved")]);
        scenes.read_with(cx, |scenes, _| {
            assert!(scenes.saving(&path("herd.bsn")).is_none());
        });

        // The whole project closes.
        let answer = save(&scenes, "herd.bsn", cx);
        wait(cx);
        scenes.update(cx, OpenScenes::let_go);
        cx.update(|_| drop((scenes, project)));
        assert_eq!(
            lines(cx),
            [line("Saving herd.bsn"), line("herd.bsn is saved")]
        );
        answer.try_send(Err(NotSaved::TookTooLong)).unwrap();
        let all = [line("herd.bsn was not saved"), line("herd.bsn is saved")];
        assert_eq!(lines(cx), all);
    }
}
