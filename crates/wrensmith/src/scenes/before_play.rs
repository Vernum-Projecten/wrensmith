// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Saves the scenes before the game starts, so that it shows what the person sees.

use std::rc::Rc;
use std::time::Duration;

use gpui_kit::component::notification::NotificationType;
use gpui_kit::{App, AppContext as _, Context, Entity, FutureExt as _, SharedString, Task, Window};
use wrensmith_desk::DeskError;
use wrensmith_link::message::{PathInProject, Refusal, SceneFile};

use super::open::{Deciding, NotSaved, send_typed, until_done};
use super::{gone, name, tab};
use crate::engine::when_all_went;
use crate::language::{Text, all_of};
use crate::messages::{self, Act, Message, Offer, Topic, Words};
use crate::panels::documents::Open;
use crate::project::Project;

/// How long the last edits have to come into their scenes.
const COMES: Duration = Duration::from_secs(5);

/// Why the game cannot start yet. Nothing was written over, and no work is lost.
pub(crate) enum NotReady {
    /// These texts stand in fields of this scene and are no values. A sentence names each.
    NoValue(Option<PathInProject>, Vec<SharedString>),
    /// This scene did not take an edit of the person, and another message says why. The news can come before its name.
    NotTaken(Option<PathInProject>),
    NotKnown(NotKnown),
    /// These scenes are not in their files.
    NotSaved(Vec<(PathInProject, WhyNot)>),
}

/// Why nobody can say that the scenes are as the person sees them.
#[derive(Clone, Copy)]
pub(crate) enum NotKnown {
    /// A scene did not take an edit of the person.
    NotTaken,
    /// An edit has not reached its scene, because the 3D view or a disk is busy.
    StillComing,
    /// Nobody answers whether everything is saved.
    Unclear,
}

pub(crate) enum WhyNot {
    /// The file is not there any more. The person decides whether it comes back.
    Gone,
    Said(Rc<NotSaved>),
}

/// Saves every open scene with work, also one without a tab, with what still stands in a field. No agent changes a scene
/// meanwhile.
pub(crate) fn save_all(
    project: &Entity<Project>,
    window: &mut Window,
    cx: &mut App,
) -> Task<Result<(), NotReady>> {
    let engine = project.read(cx).engine().clone();
    let scenes = engine.read(cx).scenes().clone();
    if scenes.read(cx).all_open().next().is_none() {
        return Task::ready(Ok(()));
    }
    let Some(deciding) = scenes.read(cx).deciding() else {
        return Task::ready(Err(NotReady::NotKnown(NotKnown::Unclear)));
    };
    let of_field = scenes.read(cx).typed_in().cloned();
    // What failed before this start is told already.
    scenes.update(cx, |it, _| drop(it.take_not_taken(|_| true)));
    let refused = deciding.refused_edits();
    let typed = send_typed(&scenes, Some(window), cx);
    if !typed.no_value.is_empty() {
        let_go(deciding, cx);
        return Task::ready(Err(NotReady::NoValue(of_field, typed.no_value)));
    }
    let mut before = vec![when_all_went(&engine, cx)];
    before.extend(scenes.read(cx).coming().map(|it| it.ends.clone()));
    let before = until_done(before, cx);
    let (tells, unsaved) = async_channel::bounded(1);
    let (holds, is_over) = async_channel::bounded::<()>(1);
    let clock = cx.background_executor().clone();
    // The end of this waits for the disk, so it happens there.
    cx.background_spawn(async move {
        let asks = async {
            for one in typed.wait.into_iter().chain(before) {
                one.await;
            }
            let came = deciding.finish_edits().answer().await;
            came.map_err(|_closed| NotKnown::Unclear)?;
            if deciding.refused_edits() != refused {
                return Err(NotKnown::NotTaken);
            }
            let unsaved = deciding.unsaved().answer().await;
            unsaved.map_err(|_closed| NotKnown::Unclear)
        };
        let now = asks.with_timeout(COMES, &clock).await;
        // Fails when nobody waits any more.
        drop(tells.send(now.unwrap_or(Err(NotKnown::StillComing))).await);
        while is_over.recv().await.is_ok() {}
    })
    .detach();
    let scenes = scenes.downgrade();
    cx.spawn(async move |cx| {
        let _holds = holds;
        let unsaved = unsaved.recv().await.unwrap_or(Err(NotKnown::Unclear));
        let saves = scenes.update(cx, |scenes, cx| {
            let lost = scenes.not_taken_in().next().cloned();
            if lost.is_some() || matches!(unsaved, Err(NotKnown::NotTaken)) {
                return Err(NotReady::NotTaken(lost));
            }
            let unsaved = unsaved.map_err(NotReady::NotKnown)?;
            let is_gone = scenes
                .all_open()
                .filter(|(_, it)| it.file == SceneFile::Gone);
            let gone: Vec<_> = is_gone
                .map(|(scene, _)| (scene.clone(), WhyNot::Gone))
                .collect();
            if !gone.is_empty() {
                return Err(NotReady::NotSaved(gone));
            }
            let all = unsaved.iter().map(|it| it.scene().clone());
            let all = all.map(|scene| (scene.clone(), scenes.save_newest(&scene, cx)));
            Ok(all.collect::<Vec<_>>())
        });
        let mut failed = Vec::new();
        for (scene, saved) in saves.unwrap_or(Err(NotReady::NotKnown(NotKnown::Unclear)))? {
            match saved.recv().await {
                Ok(Ok(())) => {}
                Ok(Err(why)) => failed.push((scene, WhyNot::Said(why))),
                Err(_closed) => return Err(NotReady::NotKnown(NotKnown::Unclear)),
            }
        }
        if failed.is_empty() {
            Ok(())
        } else {
            Err(NotReady::NotSaved(failed))
        }
    })
}

/// Lets the agents go on. The last one of a desk waits for the disk, so this happens in the background.
fn let_go(deciding: Deciding, cx: &App) {
    cx.background_spawn(async move { drop(deciding) }).detach();
}

/// Says in the corner why the game did not start, with a way to what helps.
pub(crate) fn tell(why: NotReady, project: &Project, cx: &mut Context<Project>) {
    let one = |text| (vec![messages::words(text)], None);
    let (lines, shows): (Vec<Words>, Option<(Text, Act)>) = match why {
        NotReady::NotTaken(scene) => {
            let show = scene.map(|scene| project.shows(Open { tab: tab(&scene) }, cx));
            let show = show.map(|act| (Text::new("game.not_started.show"), act));
            let what = Text::new("game.not_started.not_taken");
            (vec![messages::words(what)], show)
        }
        NotReady::NotKnown(why) => one(match why {
            NotKnown::NotTaken => Text::new("game.not_started.not_taken"),
            NotKnown::StillComing => Text::new("game.not_started.still_coming"),
            NotKnown::Unclear => Text::new("game.not_started.unclear"),
        }),
        NotReady::NoValue(scene, sentences) => {
            let lines = sentences.into_iter().map(|one| -> Words {
                let what_to_do = Text::new("game.not_started.no_value");
                Rc::new(move || what_to_do.with(&[("sentence", &one)]))
            });
            let scene = scene.map(|scene| project.shows(Open { tab: tab(&scene) }, cx));
            let panel = Open {
                tab: "inspector".into(),
            };
            let panel = project.shows(panel, cx);
            let act: Act = Rc::new(move |cx| {
                if let Some(scene) = &scene {
                    scene(cx);
                }
                panel(cx);
            });
            let show = Text::new("game.not_started.show_field");
            (lines.collect(), Some((show, act)))
        }
        NotReady::NotSaved(scenes) => {
            let names: Vec<SharedString> =
                scenes.iter().map(|(scene, _)| name(scene).into()).collect();
            let count = u64::try_from(names.len()).unwrap_or(u64::MAX);
            let Some((first, why)) = scenes.into_iter().next() else {
                return;
            };
            let which: Words = Rc::new(move || {
                let names = all_of(&names);
                Text::new("game.not_started.not_saved").count(count, &[("names", &names)])
            });
            let show = project.shows(Open { tab: tab(&first) }, cx);
            let lines: Vec<Words> = vec![which, Rc::new(move || reason(&why))];
            (lines, Some((Text::new("game.not_started.show"), show)))
        }
    };
    let offers = shows.map(|(name, act)| Offer {
        id: "show-why",
        name,
        act,
    });
    let message = Message {
        topic: Topic::GameWaits,
        kind: NotificationType::Error,
        title: messages::words(Text::new("game.title.not_started")),
        lines,
        offers: offers.into_iter().collect(),
        on_close: None,
    };
    messages::show(message, cx);
}

fn reason(why: &WhyNot) -> SharedString {
    match why {
        WhyNot::Gone => Text::new("game.not_started.gone").into(),
        WhyNot::Said(why) => match &**why {
            NotSaved::Said(DeskError::Refused(Refusal::FileChanged)) => {
                Text::new("game.not_started.changed_outside").into()
            }
            why => gone::reason(why),
        },
    }
}

#[cfg(test)]
mod tests {
    use std::thread;
    use std::time::{Duration, Instant};

    use gpui_kit::{AppContext as _, TestAppContext};

    use crate::messages::tests::{has, live_words, settle};
    use crate::project::Project;
    use crate::scenes::open::tests::{game, load, path};
    use crate::scenes::unsaved::tests::{begin, work_in};

    /// The clock stands still here, so the limit for a change on its way cannot come first.
    #[gpui_kit::test]
    fn no_game_starts_when_a_scene_does_not_take_the_last_change(cx: &mut TestAppContext) {
        let folder = game(&["a.bsn"]);
        let (window, project, scenes) = begin(&folder, cx);
        load(&scenes, &folder, "a.bsn", cx).unwrap();
        work_in("a.bsn", &scenes, cx);
        let until = scenes.update(cx, |scenes, _| {
            scenes.comes_later(path("a.bsn"), "It waits.".into())
        });
        cx.update_window(window, |_, window, cx| {
            Project::run_game(&project, window, cx);
        })
        .unwrap();
        cx.run_until_parked();
        assert!(project.read_with(cx, |it, _| it.saves_first()), "it waits");
        scenes.update(cx, |scenes, _| {
            scenes.did_not_take(path("a.bsn"), "It failed.".into());
        });
        drop(until);
        let start = Instant::now();
        while project.read_with(cx, |it, _| it.saves_first()) {
            assert!(start.elapsed().as_secs() < 60, "it never ends");
            cx.run_until_parked();
            thread::sleep(Duration::from_millis(5));
        }
        settle(cx);
        let said = live_words(window, cx).join(" ");
        assert!(said.contains("did not take your last change"), "{said}");
        assert!(has("show-why", window, cx), "it leads to the scene");
        assert!(!project.read_with(cx, |it, _| it.is_busy() || it.is_playing()));
        let text = std::fs::read_to_string(folder.path().join("a.bsn")).unwrap();
        assert!(!text.contains("#New"), "nothing is saved: {text}");
    }
}
