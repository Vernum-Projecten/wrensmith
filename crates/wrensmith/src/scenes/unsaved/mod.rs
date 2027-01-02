// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The question before unsaved work goes: with a tab, with a project, with the whole app, or with a restart for a new
//! version.
//!
//! Nothing closes before every scene in the question is saved, or the person gave up its work. Work that a scene kept
//! from an earlier time is no part of it, and stays for the next time.

mod buttons;
mod copy;
mod left;
mod rows;
#[cfg(test)]
pub(crate) mod tests;
mod words;

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use gpui_kit::assets::IconName;
use gpui_kit::base::{LogicalStyledExt, TestSupportExt};
use gpui_kit::component::dialog::DialogId;
use gpui_kit::component::live_region::LiveRegion;
use gpui_kit::component::{ActiveTheme, WindowExt, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    AnyWindowHandle, App, AppContext, AsyncWindowContext, Context, Entity, FocusHandle,
    FutureExt as _, Global, InteractiveElement, IntoElement, ParentElement, Point, Render,
    ScrollHandle, SharedString, Styled, Task, WeakEntity, Window,
};
use wrensmith_desk::{DeskError, UnsavedScene};
use wrensmith_link::message::{PathInProject, Refusal, SceneFile, SceneState};

use super::gone;
use super::open::{Deciding, NotSaved, OpenScenes, Opened, send_typed, until_done};
use crate::engine::when_all_went;
use crate::language::Text;
use crate::layouts::give_back;
use crate::pieces::{mark, text};
use crate::process;
use crate::project::{Project, leave_when_known};
use crate::projects;
use crate::theme::scaled;
use buttons::Buttons;
use copy::Copy;
use rows::{About, draw, folder_of, list};

pub(crate) use left::Left;
pub(crate) use rows::words_of_a_question;

/// How long the work may take to go.
const GOES: Duration = Duration::from_secs(5);

/// How long the last edits have to come into their scenes before the question. The answer about the work does not wait
/// for a slow disk, and this does.
const COMES: Duration = Duration::from_secs(2);

/// The answer about one save.
type Saved = Task<Result<SceneState, NotSaved>>;

/// What happens when nothing unsaved is left.
type Then = Box<dyn FnOnce(&mut Window, &mut App)>;

/// What closes.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum Closes {
    Tab(PathInProject),
    /// A scene that goes to the trash.
    Delete(PathInProject),
    Project,
    App,
    /// The app, which then starts again with a new version.
    Restart,
}

impl Closes {
    /// Whether the question is about this scene.
    fn has(&self, scene: &PathInProject) -> bool {
        match self {
            Self::Tab(own) | Self::Delete(own) => own == scene,
            _ => true,
        }
    }
}

/// One project in the question. Agents wait as long as this is there.
struct Asked {
    project: Entity<Project>,
    scenes: Entity<OpenScenes>,
    deciding: Deciding,
    /// How many edits no scene took before this question.
    refused: usize,
}

/// One scene with work that no file has.
struct Row {
    /// The place of its project in the question.
    of: usize,
    /// The work that the person sees in the question.
    seen: UnsavedScene,
    how: How,
    /// The file somewhere else that has this work too.
    copy: Option<Copy>,
}

enum How {
    Waits,
    IsSaving,
    /// A whole sentence says why.
    Failed(SharedString),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Stage {
    /// The person decides.
    Asks,
    Saves,
    /// The dialog of the system for a place is open. It stays when this question goes, so this one waits for it.
    /// The number is the row that it is for.
    Chooses(usize),
    /// The copy is being written.
    Copies,
    /// The work goes, and there is no way back.
    Goes,
    /// Everything is safe, and what was asked for happens.
    Ends,
}

impl Stage {
    pub(super) const fn has_no_way_back(self) -> bool {
        matches!(self, Self::Chooses(_) | Self::Goes | Self::Ends)
    }
}

/// The window with the question. There is one at a time, also when a person asks twice for the end.
struct Open(AnyWindowHandle);

impl Global for Open {}

/// Calls `then` at once when nothing in this project is unsaved and no game runs that would stop. Else it asks first, and
/// never calls it when the person stays.
pub(crate) fn ask(
    project: &Entity<Project>,
    closes: Closes,
    window: &mut Window,
    cx: &mut App,
    then: impl FnOnce(&mut Window, &mut App) + 'static,
) {
    let own = window.window_handle();
    match held_by(&[(project.clone(), own)], cx) {
        Held::No => {}
        Held::ByAQuestion => return,
        Held::UntilKnown(project, left, its) => {
            let asked = project.clone();
            let again = move |cx: &mut App| {
                // Fails when the window closed in the meantime.
                drop(own.update(cx, |_, window, cx| ask(&asked, closes, window, cx, then)));
            };
            return leave_when_known(&project, left, its, again, cx);
        }
    }
    open(vec![project.clone()], closes, window, cx, Box::new(then));
}

/// Ends the app, after the question when any project has unsaved work or a game that runs.
pub(crate) fn quit(cx: &mut App) {
    // The window that asks for it is busy until then.
    cx.defer(|cx| end(Closes::App, process::quit, cx));
}

/// Starts the app again with the new version, after the same question.
pub(crate) fn restart(cx: &mut App) {
    cx.defer(|cx| end(Closes::Restart, process::restart, cx));
}

/// Whether the work of scenes that closed without the person holds them here.
enum Held {
    No,
    /// It has to be saved elsewhere first.
    ByAQuestion,
    /// The disk did not say yet whether it has this work.
    UntilKnown(Entity<Project>, Entity<Left>, AnyWindowHandle),
}

/// Looks for such work. When there is a question about it, that comes to the front.
fn held_by(projects: &[(Entity<Project>, AnyWindowHandle)], cx: &mut App) -> Held {
    for (project, window) in projects {
        let left = project.read(cx).left_work();
        if let Some(left) = left.filter(|left| left.read(cx).can_be_lost()) {
            if !left.read(cx).is_shown() {
                return Held::UntilKnown(project.clone(), left, *window);
            }
            left.update(cx, Left::holds);
            let window = *window;
            // The window can be the one that asks.
            cx.defer(move |cx| drop(window.update(cx, |_, window, _| window.activate_window())));
            return Held::ByAQuestion;
        }
    }
    Held::No
}

fn end(closes: Closes, go: fn(&mut App), cx: &mut App) {
    let mut open_ones = projects::the(cx).read(cx).all_open();
    match held_by(&open_ones, cx) {
        Held::No => {}
        Held::ByAQuestion => return,
        Held::UntilKnown(project, left, its) => {
            return leave_when_known(&project, left, its, move |cx| end(closes, go, cx), cx);
        }
    }
    open_ones.retain(|(project, _)| {
        can_have_work(project, &closes, cx) || project.read(cx).is_playing()
    });
    let front = cx.active_window();
    let has = |window: &AnyWindowHandle| open_ones.iter().any(|(_, its)| its == window);
    let first = open_ones.first().map(|(_, window)| *window);
    let Some(window) = front.filter(has).or(first) else {
        go(cx);
        return;
    };
    let all = open_ones.into_iter().map(|(project, _)| project).collect();
    let asked = window.update(cx, |_, window, cx| {
        window.activate_window();
        open(all, closes, window, cx, Box::new(move |_, cx| go(cx)));
    });
    if asked.is_err() {
        // The person can ask once more, and no work is lost meanwhile.
        tracing::warn!("the app did not end, because its question found no window");
    }
}

fn scenes_of(project: &Entity<Project>, cx: &App) -> Entity<OpenScenes> {
    project.read(cx).engine().read(cx).scenes().clone()
}

/// Whether a scene is open that can have work. Only the desk knows of an edit that is still on its way.
fn can_have_work(project: &Entity<Project>, closes: &Closes, cx: &App) -> bool {
    let scenes = scenes_of(project, cx).read(cx);
    scenes.all_open().any(|(scene, _)| closes.has(scene))
}

fn open(
    projects: Vec<Entity<Project>>,
    closes: Closes,
    window: &mut Window,
    cx: &mut App,
    then: Then,
) {
    let (mut waits, mut no_value, mut no_desk) = (Vec::new(), Vec::new(), Vec::new());
    let own = window.window_handle();
    let all_open = projects::the(cx).read(cx).all_open().into_iter();
    let here = all_open.into_iter().find(|(_, window)| *window == own);
    let here = here.map(|(project, _)| project);
    let games: Vec<_> = match closes {
        Closes::Tab(_) | Closes::Delete(_) => Vec::new(),
        _ => projects.clone(),
    };
    let with_work = projects.into_iter().filter_map(|project| {
        if !can_have_work(&project, &closes, cx) {
            return None;
        }
        let scenes = scenes_of(&project, cx);
        // A field in this window can say something, and gives the focus back.
        let is_here = here.as_ref() == Some(&project);
        let refused = scenes.read(cx).refused_edits();
        let sent = send_typed(&scenes, is_here.then_some(&mut *window), cx);
        // A colour stands in the list below, which knows its scene.
        let goes = |one: SharedString| Text::new("unsaved.no_value").with(&[("sentence", &one)]);
        no_value.extend(sent.no_value.into_iter().map(goes));
        waits.extend(still_coming(&project, &scenes, &closes, cx));
        let Some(deciding) = scenes.read(cx).deciding() else {
            no_desk.push(project);
            return None;
        };
        Some(Asked {
            project,
            scenes,
            deciding,
            refused,
        })
    });
    let asked: Vec<_> = with_work.collect();
    if asked.is_empty() && !games.iter().any(|game| game.read(cx).is_playing()) {
        then(window, cx);
        return;
    }
    let other = cx.try_global::<Open>().map(|Open(window)| *window);
    if let Some(other) = other.filter(|other| cx.windows().contains(other)) {
        // Fails for the window that is busy now, and that one is in front already.
        drop(other.update(cx, |_, window, _| window.activate_window()));
        let_go(asked, cx);
        return;
    }
    // What failed before this question is told already.
    for asked in &asked {
        drop(
            asked
                .scenes
                .update(cx, |it, _| it.take_not_taken(|scene| closes.has(scene))),
        );
    }
    cx.set_global(Open(window.window_handle()));
    let question = cx.new(|cx| {
        cx.on_release(|this: &mut Question, cx| {
            let_go(std::mem::take(&mut this.asked), cx);
        })
        .detach();
        for asked in &asked {
            cx.observe_in(&asked.scenes, window, |this, scenes, window, cx| {
                this.look_at_the_desk(&scenes, window, cx);
            })
            .detach();
        }
        Question {
            closes,
            asked,
            games,
            no_desk,
            only_game: false,
            is_done: false,
            rows: Vec::new(),
            no_value,
            not_taken: Vec::new(),
            is_on_its_way: false,
            coming: Vec::new(),
            comes: None,
            stage: Stage::Asks,
            news: None,
            then: Some(then),
            save: cx.focus_handle(),
            scroll: ScrollHandle::new(),
            dialog: None,
            work: None,
        }
    });
    window
        .spawn(cx, async move |cx| {
            let is_on_its_way = !finish_edits(&question.downgrade(), waits, cx).await;
            let rows = look(&question.downgrade(), cx).await;
            // Fails when the window closed in the meantime.
            drop(cx.update(|window, cx| {
                question.update(cx, |question, cx| {
                    question.note_refusals(cx);
                    question.rows = rows;
                    question.note_what_comes(is_on_its_way, window, cx);
                    question.only_game = !question.has_work();
                });
                show(&question, window, cx);
            }));
        })
        .detach();
}

/// Waits for what the desk of a project does not have yet: a change whose file comes first, what the person did right
/// behind a click, and a move of the camera that the view looks through. Nothing when it has everything.
fn still_coming(
    project: &Entity<Project>,
    scenes: &Entity<OpenScenes>,
    closes: &Closes,
    cx: &mut App,
) -> Option<Task<()>> {
    let engine = project.read(cx).engine().clone();
    let mut all = vec![when_all_went(&engine, cx)];
    all.extend(engine.update(cx, |engine, cx| {
        engine.end_the_move(|scene| closes.has(scene), cx)
    }));
    let coming = scenes.read(cx).coming().filter(|it| closes.has(&it.scene));
    all.extend(coming.map(|it| it.ends.clone()));
    all.retain(|it| !it.is_closed());
    until_done(all, cx)
}

/// Lets the agents go on. The last one of a desk waits for the disk, so this happens in the background.
fn let_go(asked: Vec<Asked>, cx: &App) {
    let deciding: Vec<_> = asked.into_iter().map(|asked| asked.deciding).collect();
    cx.background_executor()
        .spawn(async move { drop(deciding) })
        .detach();
}

/// Waits for `first`, such as the file of a colour, which the desk knows nothing of. Then it waits until the last edits are in
/// their scenes.
async fn until_all_came(
    question: &WeakEntity<Question>,
    first: Vec<Task<()>>,
    cx: &AsyncWindowContext,
) {
    for one in first {
        one.await;
    }
    let all = question.read_with(cx, |this, _| {
        let all = this.asked.iter().map(|asked| asked.deciding.finish_edits());
        all.collect::<Vec<_>>()
    });
    for one in all.unwrap_or_default() {
        // A desk that is closed has none any more.
        drop(one.answer().await);
    }
}

/// Waits until the last edits are in their scenes, and before that for `first`. Returns whether they came in time.
async fn finish_edits(
    question: &WeakEntity<Question>,
    first: Vec<Task<()>>,
    cx: &AsyncWindowContext,
) -> bool {
    let clock = cx.background_executor().clone();
    let done = until_all_came(question, first, cx);
    let is_done = done.with_timeout(COMES, &clock).await.is_ok();
    if !is_done {
        tracing::warn!("the last edits did not come into their scenes in time");
    }
    is_done
}

/// Asks the desks what is unsaved now.
async fn look(question: &WeakEntity<Question>, cx: &mut AsyncWindowContext) -> Vec<Row> {
    let asks = question.read_with(cx, |this, _| {
        let asks = this.asked.iter().map(|asked| asked.deciding.unsaved());
        (this.closes.clone(), asks.collect::<Vec<_>>())
    });
    let Ok((closes, asks)) = asks else {
        return Vec::new();
    };
    let mut rows = Vec::new();
    for (of, unsaved) in asks.into_iter().enumerate() {
        // A desk that is closed has nothing unsaved any more.
        let unsaved = unsaved.answer().await.unwrap_or_default();
        let unsaved = unsaved.into_iter().filter(|seen| closes.has(seen.scene()));
        rows.extend(unsaved.map(|seen| Row {
            of,
            seen,
            how: How::Waits,
            copy: None,
        }));
    }
    rows
}

fn show(question: &Entity<Question>, window: &mut Window, cx: &mut App) {
    let asked = question.read(cx);
    if asked.then.is_none() {
        // Its desk closed before the person saw it.
        return;
    }
    if asked.only_game && asked.playing(cx).is_empty() {
        is_over(cx);
        question.update(cx, |question, cx| question.go(window, cx));
        return;
    }
    let buttons = cx.new(|cx| Buttons {
        _changes: cx.observe(question, |_, _, cx| cx.notify()),
        question: question.clone(),
    });
    let before = window.focused(cx);
    let (shown, is_new) = (question.clone(), Cell::new(true));
    let gives_back = Rc::new(give_back(before));
    let dialog = window.open_dialog(cx, move |dialog, window, cx| {
        let question = &shown;
        if is_new.replace(false) {
            question.read(cx).save.clone().focus(window, cx);
        }
        let (stays, gives_back) = (question.clone(), Rc::clone(&gives_back));
        dialog
            .title(SharedString::from(question.read(cx).title()))
            .width(scaled(560., cx))
            .overlay_closable(false)
            .content({
                let question = question.clone();
                move |content, _, _| content.min_h_0().child(question.clone())
            })
            .footer(buttons.clone())
            // The buttons say what they do. Enter elsewhere in the dialog does nothing.
            .on_ok(|_, _, _| false)
            .on_cancel(move |_, _, cx| !stays.read(cx).stage.has_no_way_back())
            .on_close(move |event, window, cx| {
                is_over(cx);
                gives_back(event, window, cx);
            })
    });
    question.update(cx, |question, _| question.dialog = Some(dialog));
}

fn is_over(cx: &mut App) {
    if cx.has_global::<Open>() {
        cx.remove_global::<Open>();
    }
}

struct Question {
    closes: Closes,
    asked: Vec<Asked>,
    /// The projects whose games stop.
    games: Vec<Entity<Project>>,
    /// Projects with scenes that no desk has, so nobody can say what is unsaved there.
    no_desk: Vec<Entity<Project>>,
    /// Nothing is unsaved, and the person is only asked about a game that runs.
    only_game: bool,
    /// Everything came and is saved while the question was open. The person still decides whether it closes.
    is_done: bool,
    rows: Vec<Row>,
    /// What stands in a field and cannot be saved.
    no_value: Vec<SharedString>,
    /// Edits that came too late to save, because the scene refused them.
    not_taken: Vec<SharedString>,
    /// An edit has not reached its scene, because the 3D view or a disk is busy.
    is_on_its_way: bool,
    /// A sentence for each of these that has a name.
    coming: Vec<SharedString>,
    /// Waits for them, so that nobody reads that something waits when it came.
    comes: Option<Task<()>>,
    stage: Stage,
    /// What a person has to know about the last try.
    news: Option<Text>,
    then: Option<Then>,
    save: FocusHandle,
    /// Where the list and the words are. The arrow and page keys move them while the focus is on a button.
    scroll: ScrollHandle,
    dialog: Option<DialogId>,
    /// Dropping it takes back what did not begin yet.
    work: Option<Task<()>>,
}

impl Question {
    /// Ends the question when a desk closed under it, for example because another folder is in the place of the project.
    /// Nobody answers here what is unsaved any more, so nothing closes. The question about that folder has the work.
    fn look_at_the_desk(
        &mut self,
        scenes: &Entity<OpenScenes>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.then.is_some() && !scenes.read(cx).has_desk() {
            (self.then, self.work, self.comes) = (None, None, None);
            self.close(window, cx);
        }
    }

    fn save_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        (self.stage, self.news) = (Stage::Saves, None);
        cx.notify();
        let waits = self.still_coming(cx);
        if !self.is_on_its_way && waits.is_empty() {
            self.save_rows(window, cx);
            return;
        }
        self.work = Some(cx.spawn_in(window, async move |this, cx| {
            if !finish_edits(&this, waits, cx).await {
                drop(this.update_in(cx, |this, window, cx| {
                    this.note_what_comes(true, window, cx);
                    this.note_refusals(cx);
                    this.asks_again(Text::new("unsaved.still_busy"), window, cx);
                }));
                return;
            }
            let rows = look(&this, cx).await;
            drop(this.update_in(cx, |this, window, cx| {
                this.note_what_comes(false, window, cx);
                this.take_rows(rows);
                if this.note_refusals(cx) {
                    this.asks_again(Text::new("unsaved.not_taken"), window, cx);
                } else {
                    this.save_rows(window, cx);
                }
            }));
        }));
    }

    /// Notes whether something has not reached its scene, and what.
    fn note_what_comes(&mut self, is_on_its_way: bool, window: &Window, cx: &mut Context<Self>) {
        self.is_on_its_way = is_on_its_way;
        self.coming = if is_on_its_way {
            self.what_comes(cx)
        } else {
            Vec::new()
        };
        let waits = self.still_coming(cx);
        self.comes = is_on_its_way.then(|| {
            cx.spawn_in(window, async move |this, cx| {
                until_all_came(&this, waits, cx).await;
                let rows = look(&this, cx).await;
                drop(this.update(cx, |this, cx| {
                    // A save that goes on looks by itself. A reason comes only after a press, because one that shows up
                    // just before it counts as read.
                    if this.stage == Stage::Asks && !this.has_failures(cx) {
                        (this.is_on_its_way, this.news) = (false, None);
                        this.coming.clear();
                        this.take_rows(rows);
                        this.is_done = !this.has_work();
                        if this.is_done {
                            this.news = Some(Text::new("unsaved.all_saved"));
                        }
                        cx.notify();
                    }
                }));
            })
        });
    }

    /// Whether a change did not work that the person was not told of.
    fn has_failures(&self, cx: &App) -> bool {
        self.asked.iter().any(|asked| {
            let mut not_taken = asked.scenes.read(cx).not_taken_in();
            asked.deciding.refused_edits() != asked.refused
                || not_taken.any(|scene| self.closes.has(scene))
        })
    }

    /// Names what waits for its file now.
    fn what_comes(&self, cx: &App) -> Vec<SharedString> {
        let all = self.asked.iter();
        let all = all.flat_map(|asked| asked.scenes.read(cx).coming());
        let all = all.filter(|it| self.closes.has(&it.scene));
        all.map(|it| it.sentence.clone()).collect()
    }

    /// Whether something waits for its file that the person was not told of.
    fn has_news(&self, cx: &App) -> bool {
        let mut all = self.what_comes(cx).into_iter();
        all.any(|one| !self.coming.contains(&one))
    }

    fn still_coming(&self, cx: &mut App) -> Vec<Task<()>> {
        let asked = self.asked.iter();
        let waits =
            asked.filter_map(|asked| still_coming(&asked.project, &asked.scenes, &self.closes, cx));
        waits.collect()
    }

    /// Notes the edits that no scene took since the last look. Returns whether there is one.
    fn note_refusals(&mut self, cx: &mut Context<Self>) -> bool {
        let before = self.not_taken.len();
        for asked in &mut self.asked {
            let refused = asked.deciding.refused_edits();
            let closes = &self.closes;
            let sentences = asked
                .scenes
                .update(cx, |it, _| it.take_not_taken(|scene| closes.has(scene)));
            // The desk counts for all scenes, so this can say it once too often. When two changes fail in
            // one scene, only the one with a sentence is named.
            let is_named = refused == asked.refused || !sentences.is_empty();
            asked.refused = refused;
            if !is_named {
                self.not_taken
                    .push(Text::new("unsaved.change_not_taken").into());
            }
            self.not_taken.extend(sentences);
        }
        self.not_taken.len() > before
    }

    fn save_rows(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut on_their_way = Vec::new();
        for row in &self.rows {
            let Some(asked) = self.asked.get(row.of) else {
                continue;
            };
            let scene = row.seen.scene().clone();
            let saved = asked
                .scenes
                .update(cx, |scenes, cx| scenes.save(&scene, cx));
            on_their_way.push((row.of, scene, saved));
        }
        self.follow_the_saves(on_their_way, window, cx);
    }

    /// Goes on when everything is saved. Each scene says by itself when it is, because the disk of another one can take long.
    fn follow_the_saves(
        &mut self,
        on_their_way: Vec<(usize, PathInProject, Saved)>,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let mut waits = Vec::new();
        for (of, scene, saved) in on_their_way {
            let is_it = |row: &&mut Row| row.of == of && *row.seen.scene() == scene;
            if let Some(row) = self.rows.iter_mut().find(is_it) {
                row.how = How::IsSaving;
            }
            waits.push(cx.spawn(async move |this, cx| {
                let saved = saved.await;
                this.update(cx, |this, cx| {
                    cx.notify();
                    this.is_saved(of, &scene, saved.err().as_ref())
                })
            }));
        }
        cx.notify();
        self.work = Some(cx.spawn_in(window, async move |this, cx| {
            let mut has_failed = false;
            for is_safe in waits {
                has_failed |= matches!(is_safe.await, Ok(false));
            }
            if has_failed {
                drop(this.update_in(cx, |this, window, cx| {
                    this.asks_again(Text::new("unsaved.not_all"), window, cx);
                }));
                return;
            }
            // What is left has a copy somewhere else.
            drop(this.update_in(cx, Self::go_on));
        }));
    }

    /// Returns whether the work is in a file now, which can be the copy of before.
    fn is_saved(&mut self, of: usize, scene: &PathInProject, why_not: Option<&NotSaved>) -> bool {
        let is_it = |row: &Row| row.of == of && row.seen.scene() == scene;
        match why_not {
            None => {
                self.rows.retain(|row| !is_it(row));
                true
            }
            Some(why) => {
                let Some(row) = self.rows.iter_mut().find(|row| is_it(row)) else {
                    return false;
                };
                row.how = match row.copy {
                    Some(_) => How::Waits,
                    None => How::Failed(reason(why)),
                };
                row.copy.is_some()
            }
        }
    }

    fn give_up(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.leave(Stage::Goes, window, cx);
    }

    /// Goes on when each scene that is left has a copy, or when there is none.
    fn go_on(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.leave(Stage::Ends, window, cx);
    }

    /// Gives up the work in the question, and no other.
    fn leave(&mut self, stage: Stage, window: &mut Window, cx: &mut Context<Self>) {
        (self.stage, self.news) = (stage, None);
        cx.notify();
        self.work = Some(cx.spawn_in(window, async move |this, cx| {
            let now = look(&this, cx).await;
            let going = this.update_in(cx, |this, window, cx| {
                let is_known = |row: &Row| this.rows.iter().any(|it| it.seen == row.seen);
                if !now.iter().all(is_known) || this.has_news(cx) {
                    this.look_again(now, window, cx);
                    return None;
                }
                if this.misses_a_project(cx) {
                    // Nothing is thrown away before the person knows about all of it.
                    this.close(window, cx);
                    this.go(window, cx);
                    return None;
                }
                let going = now.into_iter().filter_map(|row| {
                    let asked = this.asked.get(row.of)?;
                    Some(asked.deciding.throw_away(row.seen))
                });
                Some(going.collect::<Vec<_>>())
            });
            // It is empty when nothing is unsaved any more, and then the question ends below too.
            let Ok(Some(going)) = going else {
                return;
            };
            let clock = cx.background_executor().clone();
            let all_gone = async {
                for gone in going {
                    if let Err(error) = gone.answer().await {
                        tracing::warn!(%error, "a scene did not close");
                    }
                }
                look(&this, cx).await
            };
            // A disk that gives no answer holds nobody here. The work then comes back at the next start.
            let rows = all_gone
                .with_timeout(GOES, &clock)
                .await
                .unwrap_or_default();
            drop(this.update_in(cx, |this, window, cx| this.look_again(rows, window, cx)));
        }));
    }

    fn take_rows(&mut self, mut rows: Vec<Row>) {
        for row in &mut rows {
            // A copy has only the work that it was made from.
            let is_it = |old: &&mut Row| old.of == row.of && old.seen == row.seen;
            row.copy = self
                .rows
                .iter_mut()
                .find(is_it)
                .and_then(|old| old.copy.take());
        }
        self.rows = rows;
    }

    /// Goes on when nothing is unsaved any more. Else newer work came, and the person decides about that too.
    fn look_again(&mut self, rows: Vec<Row>, window: &mut Window, cx: &mut Context<Self>) {
        self.take_rows(rows);
        let has_news = self.has_news(cx);
        if has_news {
            self.note_what_comes(true, window, cx);
        }
        if self.rows.is_empty() && !has_news {
            self.close(window, cx);
            self.go(window, cx);
        } else {
            (self.only_game, self.is_done) = (false, false);
            let news = if self.is_safe() {
                Text::new("unsaved.safe")
            } else {
                Text::new("unsaved.newer")
            };
            self.asks_again(news, window, cx);
        }
    }

    fn asks_again(&mut self, news: Text, window: &mut Window, cx: &mut Context<Self>) {
        (self.stage, self.news) = (Stage::Asks, Some(news));
        // The news stands above everything.
        self.scroll.set_offset(Point::default());
        self.save.focus(window, cx);
        cx.notify();
    }

    fn close(&self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(dialog) = self.dialog {
            window.close_dialog_by_id(dialog, cx);
        }
        is_over(cx);
    }

    /// Whether the app ends, and a project has work or a game that this question does not know of. Work of a folder that
    /// is gone is in no open scene.
    fn misses_a_project(&self, cx: &mut App) -> bool {
        if self.closes.ends().is_none() {
            return false;
        }
        let all = projects::the(cx).read(cx).all_open();
        all.into_iter().any(|(project, _)| {
            let is_asked = self.asked.iter().any(|asked| asked.project == project)
                || self.no_desk.contains(&project);
            let has_work = !is_asked && can_have_work(&project, &self.closes, cx);
            let left = project.read(cx).left_work();
            let is_left = left.is_some_and(|left| left.read(cx).can_be_lost());
            has_work || is_left || (!self.games.contains(&project) && project.read(cx).is_playing())
        })
    }

    fn go(&mut self, window: &Window, cx: &mut Context<Self>) {
        let Some(then) = self.then.take() else {
            return;
        };
        // The other windows went on, so there can be a project in one of them that the person was not asked about.
        match self.closes.ends() {
            Some(go) if self.misses_a_project(cx) => {
                let closes = self.closes.clone();
                window.defer(cx, move |_, cx| cx.defer(move |cx| end(closes, go, cx)));
            }
            _ => {
                for asked in &self.asked {
                    asked.scenes.update(cx, |scenes, _| {
                        scenes.give_up_what_comes(|scene| self.closes.has(scene));
                    });
                }
                window.defer(cx, then);
            }
        }
    }

    fn row(&self, place: usize, row: &Row, cx: &Context<Self>) -> impl IntoElement + use<> {
        let folder = folder_of(row.seen.scene());
        let project = self.asked.get(row.of).filter(|_| self.asked.len() > 1);
        let more = match project {
            Some(asked) => {
                let project = asked.project.read(cx).name();
                Text::new("unsaved.in_project").with(&[("project", &project), ("folder", &folder)])
            }
            None => folder.into(),
        };
        let scenes = self.asked.get(row.of).map(|asked| asked.scenes.read(cx));
        let state = scenes.and_then(|scenes| scenes.get(row.seen.scene()));
        let is_gone = matches!(state, Some(Opened::IsOpen(state)) if state.file == SceneFile::Gone);
        let says = match &row.how {
            How::Waits => row.copy.as_ref().map(Copy::words),
            How::IsSaving => Some(SharedString::from(Text::new("unsaved.is_saving"))),
            How::Failed(why) => Some(why.clone()),
        };
        let about = About {
            scene: row.seen.scene(),
            folder: more,
            how: &row.how,
            has_copy: row.copy.is_some(),
            is_gone,
            says,
        };
        draw(place, about, self.copy_button(place, row, cx), cx)
    }
}

fn reason(why: &NotSaved) -> SharedString {
    match why {
        NotSaved::Said(DeskError::Refused(Refusal::FileChanged)) => {
            Text::new("unsaved.changed_outside").into()
        }
        why => gone::reason(why),
    }
}

impl Render for Question {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let rows = self.rows.iter().enumerate();
        let rows: Vec<_> = rows.map(|(place, one)| self.row(place, one, cx)).collect();
        let playing = self.playing(cx);
        let about_games = if self.only_game {
            self.about_games(&playing, cx)
        } else {
            (!playing.is_empty()).then(|| Text::new("unsaved.ends_game").into())
        };
        let news = self.news.map_or_default(SharedString::from);
        let sentences = self.no_value.iter().chain(&self.not_taken);
        let trash = matches!(self.closes, Closes::Delete(_)).then(|| {
            let words = match (self.is_safe(), cfg!(windows)) {
                (false, false) => Text::new("unsaved.trash"),
                (false, true) => Text::new("unsaved.trash_windows"),
                (true, false) => Text::new("unsaved.trash_with_copy"),
                (true, true) => Text::new("unsaved.trash_with_copy_windows"),
            };
            text("trash", words)
        });
        let words = v_flex()
            .flex_shrink_0()
            .w_full()
            .gap_3()
            // It stays without words too, so that a screen reader hears them when they come.
            .child(
                LiveRegion::new("news", news)
                    .assertive()
                    .when(self.news.is_none(), Styled::absolute),
            )
            // What Enter does stands above the scenes, where it is in sight at once.
            .children(trash)
            .children(
                (self.is_on_its_way && self.coming.is_empty())
                    .then(|| text("on-its-way", Text::new("unsaved.on_its_way"))),
            )
            .children(
                self.coming
                    .iter()
                    .enumerate()
                    .map(|(place, words)| text(("coming", place), words.clone())),
            )
            .children(sentences.enumerate().map(|(place, words)| {
                h_flex()
                    .id(("no-value", place))
                    .test_support()
                    .flex_row_dir(cx)
                    .items_start()
                    .gap_2()
                    .child(mark(IconName::TriangleAlert).text_color(cx.theme().warning))
                    .child(text("words", words.clone()).flex_1().min_w_0())
            }))
            .children((!rows.is_empty()).then(|| list(rows, cx)))
            .children(about_games.map(|words: SharedString| text("game", words)))
            .into_any_element();
        words_of_a_question("unsaved-question", &self.scroll, None, words, cx)
    }
}
