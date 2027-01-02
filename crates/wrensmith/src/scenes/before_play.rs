// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Saves the scenes before the game starts, so that it shows what the person sees.

use std::rc::Rc;
use std::time::Duration;

use gpui_kit::component::notification::NotificationType;
use gpui_kit::{App, AppContext as _, Context, Entity, FutureExt as _, SharedString, Task, Window};
use wrensmith_desk::DeskError;
use wrensmith_link::message::{PathInProject, Refusal};

use super::open::{NotSaved, send_typed, until_done};
use super::{gone, name, tab};
use crate::engine::when_all_went;
use crate::language::{Text, all_of};
use crate::messages::{self, Message, Offer, Topic, Words};
use crate::panels::documents::Open;
use crate::project::Project;

/// How long the last edits have to come into their scenes.
const COMES: Duration = Duration::from_secs(5);

/// Why the game cannot start yet.
pub(crate) enum NotReady {
    /// An edit has not reached its scene, because the 3D view or a disk is busy.
    StillComing,
    /// These scenes are not in their files.
    NotSaved(Vec<(PathInProject, Rc<NotSaved>)>),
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
    let has_any = scenes.read(cx).all_open().next().is_some();
    let Some(deciding) = scenes.read(cx).deciding().filter(|_| has_any) else {
        return Task::ready(Ok(()));
    };
    let typed = send_typed(&scenes, Some(window), cx).wait;
    let mut before = vec![when_all_went(&engine, cx)];
    before.extend(scenes.read(cx).coming().map(|it| it.ends.clone()));
    let before = until_done(before, cx);
    let (tells, unsaved) = async_channel::bounded(1);
    let (holds, is_over) = async_channel::bounded::<()>(1);
    let clock = cx.background_executor().clone();
    // The end of this waits for the disk, so it happens there.
    cx.background_spawn(async move {
        let comes = async {
            for one in typed.into_iter().chain(before) {
                one.await;
            }
            deciding.finish_edits().answer().await
        };
        let now = match comes.with_timeout(COMES, &clock).await {
            Ok(_) => Some(deciding.unsaved().answer().await.unwrap_or_default()),
            Err(_timeout) => None,
        };
        // Fails when nobody waits any more.
        drop(tells.send(now).await);
        while is_over.recv().await.is_ok() {}
    })
    .detach();
    let scenes = scenes.downgrade();
    cx.spawn(async move |cx| {
        let _holds = holds;
        let unsaved = unsaved.recv().await.ok().flatten();
        let unsaved = unsaved.ok_or(NotReady::StillComing)?;
        let saves = scenes.update(cx, |scenes, cx| {
            let all = unsaved.iter().map(|it| it.scene().clone());
            let all = all.map(|scene| (scene.clone(), scenes.save_newest(&scene, cx)));
            all.collect::<Vec<_>>()
        });
        let mut failed = Vec::new();
        // It fails when the window closed in the meantime, and then no game starts either.
        for (scene, saved) in saves.unwrap_or_default() {
            if let Ok(Err(why)) = saved.recv().await {
                failed.push((scene, why));
            }
        }
        if failed.is_empty() {
            Ok(())
        } else {
            Err(NotReady::NotSaved(failed))
        }
    })
}

/// Says in the corner why the game did not start, with a way to the scene. There is what helps, such as comparing.
pub(crate) fn tell(why: NotReady, project: &Project, cx: &mut Context<Project>) {
    let (lines, offers): (Vec<Words>, _) = match why {
        NotReady::StillComing => {
            let line = messages::words(Text::new("game.not_started.still_coming"));
            (vec![line], Vec::new())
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
            let show = Open { tab: tab(&first) };
            let show = Offer {
                id: "show-scene",
                name: Text::new("game.not_started.show"),
                act: project.shows(show, cx),
            };
            (vec![which, Rc::new(move || reason(&why))], vec![show])
        }
    };
    let message = Message {
        topic: Topic::GameWaits,
        kind: NotificationType::Error,
        title: messages::words(Text::new("game.title.not_started")),
        lines,
        offers,
        on_close: None,
    };
    messages::show(message, cx);
}

fn reason(why: &NotSaved) -> SharedString {
    match why {
        NotSaved::Said(DeskError::Refused(Refusal::FileChanged)) => {
            Text::new("game.not_started.changed_outside").into()
        }
        why => gone::reason(why),
    }
}
