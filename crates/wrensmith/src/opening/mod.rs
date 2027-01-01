// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Opening a project: looking at the folder, asking what has to be asked, and then its window.
//!
//! Nothing of a project runs here (PRJ-4, GIT-6). Every step reads files in the background, and
//! only the person's answer gives the proof that a build needs. One folder is opened at a time,
//! and others wait, so there is never more than one question.
//!
//! - `look`: the work in the background
//! - `refusal`: why a folder does not open
//! - `dialog`: the one dialog that shows how far it is, and what it asks
//! - `question`: what a person has to know before they trust a project
//! - `git`: the same for Git alone
//! - `details`: the names behind it, in pages
//! - `keep`: the answers

mod details;
mod dialog;
mod git;
mod keep;
mod look;
mod question;
mod refusal;
#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use gpui_kit::component::dialog::DialogId;
use gpui_kit::{
    AnyWindowHandle, App, AppContext, ClickEvent, Context, Entity, FocusHandle, Global,
    PathPromptOptions, ScrollHandle, SharedString, Task, WeakEntity, actions,
};
use serde::{Deserialize, Serialize};
use wrensmith_project::create::Created;
use wrensmith_project::layout::LayoutOwner;
use wrensmith_project::look::Game;
use wrensmith_project::{ProjectRoot, readable};

use crate::language::Text;
use crate::menus::{MenuName, Menus, Place};
use crate::project::{Found, Project};
use crate::{MainWindow, home, process, projects, tasks, tools};
use look::{Asked, Looked};
use refusal::Refusal;

pub(crate) use keep::forget;

actions!(
    wrensmith,
    [
        /// Asks for a folder, and opens the project in it.
        OpenProject,
    ]
);

/// A look at a folder that takes longer than this shows itself.
const SHOWS_AFTER: Duration = Duration::from_millis(400);

/// How long a question is on the screen before its buttons take a click. A double click on
/// something before it would agree to a question that nobody read.
///
/// Firefox waits as long, with `security.dialog_enable_delay`.
/// <https://github.com/mozilla-firefox/firefox/blob/main/modules/libpref/init/all.js>
const READABLE: Duration = Duration::from_secs(1);

pub(crate) fn add_items(menus: &mut Menus) {
    menus.item_with_keys(
        Place(MenuName::File, 10, 20),
        Text::new("menu.file.open_project"),
        OpenProject,
        "mod-o",
    );
}

pub(crate) fn connect(cx: &mut App) {
    cx.on_action(|_: &OpenProject, cx| {
        // The Dock menu asks while another app is in front.
        process::come_forward(cx);
        choose_folder(cx);
    });
}

/// Asks the system for a folder, and opens it.
pub(crate) fn choose_folder(cx: &mut App) {
    let chosen = cx.prompt_for_paths(PathPromptOptions {
        files: false,
        directories: true,
        multiple: false,
        prompt: Some(Text::new("opening.choose").into()),
    });
    let task = cx.spawn(async move |cx| {
        // The person closed the dialog of the system, or there is none on this Linux.
        let answer = chosen.await;
        cx.update(|cx| match answer {
            Ok(Ok(Some(folders))) => open_all(folders, cx),
            Ok(Ok(None)) | Err(_) => {}
            Ok(Err(error)) => {
                tracing::warn!(%error, "the system shows no dialog for a folder");
                the(cx).update(cx, |this, cx| {
                    this.add(Request::new(PathBuf::new()).refused(Refusal::NoDialog), cx);
                });
            }
        });
    });
    tasks::keep(task, cx);
}

/// Opens each of these folders, one after the other.
pub(crate) fn open_all(folders: Vec<PathBuf>, cx: &mut App) {
    let opening = the(cx);
    opening.update(cx, |this, cx| {
        for folder in folders {
            this.add(Request::new(folder), cx);
        }
    });
}

/// Goes on after a window closed, because it can have taken a question along.
pub(crate) fn look_for_a_window(cx: &mut App) {
    if let Some(TheOpening(opening)) = cx.try_global::<TheOpening>() {
        opening.clone().update(cx, Opening::next);
    }
}

/// Opens folders that a start of the app asks for. The jump list of Windows does that too, so a
/// project of the list keeps its game.
pub(crate) fn open_known(folders: Vec<PathBuf>, cx: &mut App) {
    let projects = projects::the(cx);
    if !matches!(projects.read(cx).recent(), projects::Recent::Loading) {
        for folder in folders {
            open_again(folder, cx);
        }
        return;
    }
    // The first start comes before the list, which knows the game of each project.
    let mut folders = Some(folders);
    cx.observe(&projects, move |projects, cx| {
        let is_read = !matches!(projects.read(cx).recent(), projects::Recent::Loading);
        for folder in folders.take_if(|_| is_read).into_iter().flatten() {
            open_again(folder, cx);
        }
    })
    .detach();
}

/// Opens a project of the list, with the game that it had the last time.
pub(crate) fn open_again(folder: PathBuf, cx: &mut App) {
    let request = Request {
        takes_last_game: true,
        ..Request::new(folder)
    };
    the(cx).update(cx, |this, cx| this.add(request, cx));
}

/// A project that was open before the app restarted.
#[derive(Clone, Debug, Deserialize, Serialize)]
pub(crate) struct Again {
    pub(crate) folder: PathBuf,
    pub(crate) game: Option<String>,
    pub(crate) is_trusted: bool,
}

/// Opens the projects of before a restart. One that nobody trusted opens so again.
pub(crate) fn open_after_restart(projects: Vec<Again>, cx: &mut App) {
    the(cx).update(cx, |this, cx| {
        for project in projects {
            let request = Request {
                game: project.game,
                without_trust: !project.is_trusted,
                ..Request::new(project.folder)
            };
            this.add(request, cx);
        }
    });
}

/// Returns the package of the game that a project of the list had the last time, by the real folder of it.
fn last_game(folder: &Path, cx: &mut App) -> Option<String> {
    let projects = projects::the(cx);
    let projects::Recent::Known(entries) = projects.read(cx).recent() else {
        return None;
    };
    let mut entries = entries.iter();
    let known = entries.find(|entry| readable(entry.project.folder.raw()) == readable(folder))?;
    Some(known.project.package.raw().clone())
}

/// Opens a project that the app has just made. It asks only when something above it starts
/// programs.
pub(crate) fn open_new(
    created: &Created,
    package: String,
    title: String,
    wants_git: bool,
    cx: &mut App,
) {
    // It is there from now on, whatever the person answers.
    let root = created.root().clone();
    projects::the(cx).update(cx, |projects, cx| projects.opened(root, package, title, cx));
    let request = Request {
        created: Some(created.clone()),
        wants_git,
        ..Request::new(created.root().folder().to_owned())
    };
    the(cx).update(cx, |this, cx| this.add(request, cx));
}

/// Looks at an open project again, and asks what changed.
pub(crate) fn ask_again(
    folder: PathBuf,
    game: Option<String>,
    project: &Entity<Project>,
    cx: &mut App,
) {
    let request = Request {
        game,
        into: Some(project.downgrade()),
        ..Request::new(folder)
    };
    the(cx).update(cx, |this, cx| this.add(request, cx));
}

/// Asks about Git only, in a project that is open and trusted.
pub(crate) fn ask_about_git(project: &Entity<Project>, cx: &mut App) {
    let request = Request {
        into: Some(project.downgrade()),
        only_git: true,
        ..Request::new(project.read(cx).root().folder().to_owned())
    };
    the(cx).update(cx, |this, cx| this.add(request, cx));
}

/// One folder that somebody wants to open.
#[derive(Clone, Debug)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each says one thing about the request, and any two can be true"
)]
struct Request {
    folder: PathBuf,
    /// The game to take when the folder has several.
    game: Option<String>,
    /// Whether that is the one of the last time, when the list knows it.
    takes_last_game: bool,
    /// The open project that gets the answer, in place of a new window.
    into: Option<WeakEntity<Project>>,
    created: Option<Created>,
    wants_git: bool,
    only_git: bool,
    /// The person opened it so before the restart, and nobody asks again.
    without_trust: bool,
    /// How often the person looked again. A disk that is slow gets twice the time each time.
    looks_again: u32,
    /// Something went wrong before there was a folder.
    refusal: Option<Refusal>,
}

impl Request {
    fn new(folder: PathBuf) -> Self {
        Self {
            folder,
            game: None,
            takes_last_game: false,
            into: None,
            created: None,
            wants_git: false,
            only_git: false,
            without_trust: false,
            looks_again: 0,
            refusal: None,
        }
    }

    /// Whether both only open the same folder, so that one answer is enough.
    fn asks_the_same_as(&self, other: &Self) -> bool {
        let only_opens =
            |it: &Self| it.into.is_none() && it.created.is_none() && it.refusal.is_none();
        only_opens(self) && only_opens(other) && readable(&self.folder) == readable(&other.folder)
    }

    fn refused(self, refusal: Refusal) -> Self {
        Self {
            refusal: Some(refusal),
            ..self
        }
    }
}

/// How far the folder is that is being opened.
#[derive(Debug)]
enum Stage {
    Looking,
    Refused(Refusal),
    /// The folder has several games.
    Choose {
        look: Box<Looked>,
        chosen: usize,
    },
    /// The person has to say whether they trust it.
    Ask(Box<Asked>),
    /// The same for Git only.
    AskGit(Box<Asked>),
}

/// The folder that is being opened now.
#[derive(Debug)]
struct Now {
    /// Tells this one apart from an earlier one, whose answer can still come.
    number: u64,
    request: Request,
    stage: Stage,
    /// The answer is being kept, so the buttons do nothing.
    is_keeping: bool,
    /// The rows of the question whose details are open, with how many pages of them.
    open_rows: BTreeMap<question::Row, usize>,
    stop: Arc<AtomicBool>,
    /// Whether the person was in the app when it began. They can go to another one before the dialog comes.
    began_in_front: bool,
    dialog: Option<(AnyWindowHandle, DialogId)>,
    /// On the button that changes nothing. The question starts there. Each one has its own, because
    /// the dialog of the last one still fades out.
    safe: FocusHandle,
    work: Task<()>,
    _shows: Task<()>,
}

type Look = dyn Fn(&Path, Option<&str>, Duration, &AtomicBool) -> Option<Result<Looked, Refusal>>
    + Send
    + Sync;

/// Opens one folder after the other.
struct Opening {
    /// How it looks at a folder. A test has a disk that never answers.
    looks: Arc<Look>,
    /// How long each of the two looks may take at first.
    limit: Duration,
    waiting: VecDeque<Request>,
    now: Option<Now>,
    number: u64,
    needs_focus: bool,
    scroll: ScrollHandle,
    /// Since when the present stage is on the screen.
    seen: Option<Instant>,
    /// When the last press on the buttons began.
    pressed: Option<Instant>,
    /// A project got its window, so the start screen goes when nothing asks in it any more.
    closes_home: bool,
}

struct TheOpening(Entity<Opening>);

impl Global for TheOpening {}

fn the(cx: &mut App) -> Entity<Opening> {
    if let Some(TheOpening(opening)) = cx.try_global::<TheOpening>() {
        return opening.clone();
    }
    let opening = cx.new(|_| Opening {
        looks: Arc::new(look::look),
        limit: look::LIMIT,
        waiting: VecDeque::new(),
        now: None,
        number: 0,
        needs_focus: false,
        scroll: ScrollHandle::new(),
        seen: None,
        pressed: None,
        closes_home: false,
    });
    cx.set_global(TheOpening(opening.clone()));
    opening
}

impl Opening {
    fn add(&mut self, request: Request, cx: &mut Context<Self>) {
        let now = self.now.iter().map(|now| &now.request);
        let mut known = now.chain(&self.waiting);
        let is_known = known.any(|known| known.asks_the_same_as(&request));
        if !is_known {
            self.waiting.push_back(request);
        }
        self.next(cx);
        let asks = self.now.as_ref().and_then(|now| now.dialog.as_ref());
        if let Some((window, _)) = asks.filter(|_| is_known || !self.waiting.is_empty()) {
            let window = *window;
            // The person comes from somewhere else, and sees here what the folder waits for.
            cx.defer(move |cx| {
                // Fails when the window closes at this moment.
                drop(window.update(cx, |_, window, _| window.activate_window()));
            });
            cx.notify();
        }
    }

    /// Begins with the next folder, when none is being opened.
    fn next(&mut self, cx: &mut Context<Self>) {
        // A window that closed took its question along, and that counts as Cancel.
        let is_gone = self
            .now
            .as_ref()
            .and_then(|now| now.dialog)
            .is_some_and(|(asks, _)| {
                let mut open = cx.windows().into_iter();
                open.all(|window| window.window_id() != asks.window_id())
            });
        if is_gone && let Some(now) = self.now.take() {
            now.stop.store(true, Ordering::Relaxed);
        }
        if self.now.is_some() {
            return;
        }
        let Some(request) = self.waiting.pop_front() else {
            if std::mem::take(&mut self.closes_home) {
                home::close(cx);
            }
            return;
        };
        self.begin(request, cx);
    }

    fn begin(&mut self, request: Request, cx: &mut Context<Self>) {
        self.number = self.number.saturating_add(1);
        let number = self.number;
        let stop = Arc::new(AtomicBool::new(false));
        let work = match request.refusal.clone() {
            Some(refusal) => cx.spawn(async move |this, cx| {
                // Fails when the app ends.
                drop(this.update(cx, |this, cx| {
                    this.show(number, Stage::Refused(refusal), cx);
                }));
            }),
            None => self.look(number, &request, &stop, cx),
        };
        let shows = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SHOWS_AFTER).await;
            // Fails when the app ends.
            drop(this.update(cx, |_, cx| dialog::open(cx.entity(), number, cx)));
        });
        self.now = Some(Now {
            number,
            request,
            stage: Stage::Looking,
            is_keeping: false,
            open_rows: BTreeMap::new(),
            stop,
            began_in_front: cx.active_window().is_some(),
            dialog: None,
            safe: cx.focus_handle(),
            work,
            _shows: shows,
        });
        self.needs_focus = true;
        cx.notify();
    }

    fn look(
        &self,
        number: u64,
        request: &Request,
        stop: &Arc<AtomicBool>,
        cx: &mut Context<Self>,
    ) -> Task<()> {
        let (folder, game) = (request.folder.clone(), request.game.clone());
        let stop = Arc::clone(stop);
        let (look, limit) = (Arc::clone(&self.looks), self.time_for(request));
        let work = move || look(&folder, game.as_deref(), limit, &stop);
        let looking = tasks::on_own_thread("look", work, cx);
        cx.spawn(async move |this, cx| {
            // Nothing comes back when the person stopped it.
            if let Some(looked) = looking.await {
                // Fails when the app ends.
                drop(this.update(cx, |this, cx| this.looked(number, looked, cx)));
            }
        })
    }

    fn time_for(&self, request: &Request) -> Duration {
        let times = 2_u32.saturating_pow(request.looks_again);
        self.limit.saturating_mul(times)
    }

    /// Returns what the dialog of this one shows, or nothing when it is over.
    fn asks(&self, number: u64) -> Option<&Now> {
        self.now.as_ref().filter(|now| now.number == number)
    }

    /// Returns what is being opened now, when it is still this one.
    fn at(&mut self, number: u64) -> Option<&mut Now> {
        self.now.as_mut().filter(|now| now.number == number)
    }

    fn looked(&mut self, number: u64, looked: Result<Looked, Refusal>, cx: &mut Context<Self>) {
        let Some(now) = self.at(number) else {
            return;
        };
        let is_again = now.request.into.is_some();
        let takes_last_game = now.request.takes_last_game;
        match looked {
            Err(refusal) => self.show(number, Stage::Refused(refusal), cx),
            Ok(looked) => {
                let folder = looked.look.root.folder().to_owned();
                let projects = projects::the(cx);
                let is_open = !is_again
                    && projects.update(cx, |projects, cx| projects.bring_forward(&folder, cx));
                if is_open {
                    self.finish(cx);
                    return;
                }
                let last = takes_last_game.then(|| last_game(&folder, cx)).flatten();
                let last = looked
                    .games
                    .iter()
                    .position(|game| Some(game.name.raw()) == last.as_ref());
                if let Some(last) = last {
                    self.ask(number, looked, last, cx);
                } else if looked.games.len() > 1 {
                    let look = Box::new(looked);
                    self.show(number, Stage::Choose { look, chosen: 0 }, cx);
                } else {
                    self.ask(number, looked, 0, cx);
                }
            }
        }
    }

    /// Finds out whether the person trusts the project already.
    fn ask(&mut self, number: u64, looked: Looked, chosen: usize, cx: &mut Context<Self>) {
        let file = projects::the(cx).read(cx).trust_file();
        let own = tools::own(cx);
        let Some(limit) = self.asks(number).map(|now| self.time_for(&now.request)) else {
            return;
        };
        let Some(now) = self.at(number) else {
            return;
        };
        now.stage = Stage::Looking;
        let (created, only_git) = (now.request.created.clone(), now.request.only_git);
        let without_trust = now.request.without_trust;
        let stop = Arc::clone(&now.stop);
        let work = cx.spawn(async move |this, cx| {
            let (own, file) = match (own.await, file) {
                (Some(own), Some(file)) => (own, file),
                (own, _) => {
                    let why = if own.is_some() {
                        Refusal::NoHome
                    } else {
                        Refusal::NoPrograms
                    };
                    // Fails when the app ends.
                    drop(this.update(cx, |this, cx| {
                        this.show(number, Stage::Refused(why), cx);
                    }));
                    return;
                }
            };
            let work = move || {
                let created = created.as_ref();
                look::ask(looked, chosen, &own, &file, created, limit, &stop)
            };
            let asking = cx.update(|cx| tasks::on_own_thread("question", work, cx));
            // Nothing comes back when the person stopped it.
            let Some(answer) = asking.await else {
                return;
            };
            // Fails when the app ends.
            drop(this.update(cx, |this, cx| match answer {
                // First, because the folder can have an answer of long ago.
                Ok(answer) if without_trust => this.open(answer.without_trust(), cx),
                Err(refusal) => this.show(number, Stage::Refused(refusal), cx),
                Ok(look::Answer::Trusted(found, not_kept)) => {
                    if let Some(why) = not_kept {
                        keep::tell(&why, cx);
                    }
                    if only_git && look::has_open_question_about_git(&found) {
                        if let Some(asked) = look::about_git(*found) {
                            this.show(number, Stage::AskGit(Box::new(asked)), cx);
                        }
                    } else {
                        this.open(*found, cx);
                    }
                }
                Ok(look::Answer::Ask(asked)) => this.show(number, Stage::Ask(asked), cx),
            }));
        });
        if let Some(now) = self.at(number) {
            now.work = work;
        }
        cx.notify();
    }

    /// Goes on with the game that the person chose.
    fn choose(&mut self, cx: &mut Context<Self>) {
        let Some(now) = &mut self.now else {
            return;
        };
        let number = now.number;
        if let Stage::Choose { look, chosen } = std::mem::replace(&mut now.stage, Stage::Looking) {
            self.ask(number, *look, chosen, cx);
        }
    }

    /// Shows the next stage in the dialog, and opens that when it is not there.
    fn show(&mut self, number: u64, stage: Stage, cx: &mut Context<Self>) {
        let Some(now) = self.at(number) else {
            return;
        };
        now.stage = stage;
        now.is_keeping = false;
        let dialog = now.dialog;
        self.seen = None;
        self.needs_focus = true;
        self.scroll = ScrollHandle::new();
        cx.notify();
        match dialog {
            // The title and the size belong to the window, which does not follow this entity.
            Some((window, _)) => cx.defer(move |cx| {
                // NOTE: no specification governs this: our own design. A window that closed took
                // the question with it, and that counts as Cancel.
                drop(window.update(cx, |_, window, _| window.refresh()));
            }),
            None => dialog::open(cx.entity(), number, cx),
        }
    }

    /// Opens the window of a project, or gives the answer to the one that asked.
    fn open(&mut self, found: Found, cx: &mut Context<Self>) {
        let request = self.now.as_ref().map(|now| now.request.clone());
        let into = request.as_ref().and_then(|request| request.into.clone());
        let only_git = request.as_ref().is_some_and(|request| request.only_git);
        let wants_git = request.is_some_and(|request| request.wants_git);
        let root = found.root.clone();
        let (package, title) = (
            found.game.name.raw().clone(),
            found.game.title.raw().clone(),
        );
        match into {
            Some(project) => {
                // Fails when the window closed while the person read the question.
                drop(project.update(cx, |project, cx| {
                    if only_git {
                        project.take_answer_about_git(found, cx);
                    } else {
                        project.take(found, cx);
                    }
                }));
            }
            None => open_window(found, wants_git, cx),
        }
        projects::the(cx).update(cx, |projects, cx| projects.opened(root, package, title, cx));
        self.finish(cx);
    }

    /// Leaves without a change, as the person asked. An open project stays as it is.
    fn cancel(&mut self, number: u64, cx: &mut Context<Self>) {
        let Some(now) = self.at(number) else {
            return;
        };
        // The files of a new project are there, so it is in the list, where it can be opened.
        if now.request.created.is_some() {
            home::show(home::Page::Projects, cx);
        }
        self.finish(cx);
    }

    /// Notes that the present stage of this one is on the screen.
    fn is_seen(&mut self, number: u64, now: Instant) {
        if self.asks(number).is_some() {
            self.seen.get_or_insert(now);
        }
    }

    /// Notes that a press on a button begins.
    const fn is_pressed(&mut self, now: Instant) {
        self.pressed = Some(now);
    }

    /// Whether a click is about what the person could read. A press counts from its start.
    fn takes(&mut self, click: &ClickEvent, now: Instant) -> bool {
        let began = match click {
            ClickEvent::Mouse(_) => self.pressed.take().unwrap_or(now),
            _ => now,
        };
        let seen = self.seen;
        seen.is_some_and(|seen| {
            began
                .checked_duration_since(seen)
                .is_some_and(|readable| readable >= READABLE)
        })
    }

    /// Shows more names behind a row. The button goes with the last page, so the focus goes to the
    /// one that changes nothing.
    fn next_page(&mut self, row: question::Row, is_last: bool, cx: &mut Context<Self>) {
        self.needs_focus |= is_last;
        if let Some(now) = &mut self.now {
            let pages = now.open_rows.entry(row).or_insert(1);
            *pages = pages.saturating_add(1);
            cx.notify();
        }
    }

    /// Lets the start screen go after the window of a project came.
    fn has_window(&mut self, cx: &mut Context<Self>) {
        self.closes_home = true;
        self.next(cx);
    }

    /// Closes the dialog and goes on with the next folder.
    fn finish(&mut self, cx: &mut Context<Self>) {
        if let Some(now) = self.now.take() {
            now.stop.store(true, Ordering::Relaxed);
            if let Some((window, dialog)) = now.dialog {
                dialog::close(window, dialog, cx);
            }
        }
        cx.notify();
        self.next(cx);
    }

    /// Leaves this folder and opens another one, such as the workspace above it.
    fn open_instead(&mut self, folder: PathBuf, cx: &mut Context<Self>) {
        self.waiting.push_front(Request::new(folder));
        self.finish(cx);
    }
}

/// Opens a window for a project that has none, and closes the start screen behind it.
fn open_window(found: Found, wants_git: bool, cx: &mut App) {
    let root: ProjectRoot = found.root.clone();
    let opening = MainWindow::open_for(LayoutOwner::Project(root.clone()), cx);
    // The call above made the project, and the window comes a little later.
    let projects = projects::the(cx);
    let project = projects.read(cx).open_in(root.folder()).cloned();
    let Some(project) = project else {
        return;
    };
    project.update(cx, |project, cx| {
        project.take(found, cx);
        if wants_git {
            project.start_repository(cx);
        }
    });
    let task = cx.spawn(async move |cx| {
        let opened = opening.await;
        cx.update(|cx| match opened {
            Ok(()) => the(cx).update(cx, Opening::has_window),
            Err(error) => {
                tracing::error!(%error, "the window of a project did not open");
                projects::the(cx).update(cx, |projects, cx| projects.closed(&root, cx));
                let request = Request::new(root.folder().to_owned());
                the(cx).update(cx, |this, cx| {
                    this.add(request.refused(Refusal::NoWindow), cx);
                });
            }
        });
    });
    tasks::keep(task, cx);
}

/// Writes a game for a list of several: its package, and where it is. A project can call its game anything, also
/// what reads as a word of ours, so no question shows that.
fn game_words(game: &Game) -> (SharedString, SharedString) {
    let folder = game
        .manifest
        .relative()
        .parent()
        .unwrap_or_else(|| Path::new(""));
    (
        game.name.to_string().into(),
        projects::words::folder(folder, None),
    )
}
