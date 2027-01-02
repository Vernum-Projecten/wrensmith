// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Everything that the thread of the desk has.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, PoisonError};
use std::task::Waker;
use std::time::{Duration, Instant};

use async_channel::{Sender, TrySendError, bounded};
use wrensmith_link::Trouble;
use wrensmith_link::app::Engine;
use wrensmith_link::message::{
    Event, FolderFound, PathInProject, SceneAuthor, SceneChanges, ThingAt,
};
use wrensmith_project::{ProjectRoot, WrongFolder};
use wrensmith_scene::Done;

use crate::News;
use crate::ask::{DeskError, Reply};
use crate::bell::Bell;
use crate::copy::SceneCopy;
use crate::disk::Disk;
use crate::drag::{Drag, DragView};
use crate::open::{Opened, Scenes, to_message};
use crate::project::{self, DragSlot, ProjectNumber, ReadsLists, UnsavedScene};
use crate::questions::{Circles, Questions};
use crate::view::View;

/// The most news that waits for an app that is busy.
const MOST_WAITING: usize = 64;

/// The most news on its way that the app has not looked at.
const MOST_NEWS: usize = 64;

/// How long the desk rests while edits wait to be kept, or news for the app.
const SHORT_REST: Duration = Duration::from_millis(200);

/// How long it rests when nothing is to be done. Everything that comes from outside rings.
const LONG_REST: Duration = Duration::from_secs(60);

/// The project that is open.
#[derive(Debug)]
struct Current {
    number: ProjectNumber,
    root: ProjectRoot,
    app: Sender<News>,
    dragged: DragSlot,
    /// How many windows ask the person about unsaved edits.
    asks: Arc<AtomicUsize>,
    refusals: Arc<AtomicUsize>,
    reads_lists: ReadsLists,
}

#[derive(Debug)]
pub(crate) struct Room {
    project: Option<Current>,
    pub(crate) scenes: Scenes,
    pub(crate) disk: Disk,
    pub(crate) view: View,
    pub(crate) questions: Questions,
    pub(crate) circles: Circles,
    pub(crate) drag: Option<Drag>,
    /// Those that began before the engine told the end of the one before.
    pub(crate) next_drags: VecDeque<Drag>,
    pub(crate) bell: Bell,
    waker: Waker,
    waiting: VecDeque<News>,
    /// How many projects and scenes were opened.
    count: u64,
}

impl Room {
    pub(crate) fn new(folder: Option<std::path::PathBuf>, bell: Bell) -> Self {
        Self {
            project: None,
            scenes: Scenes::default(),
            disk: Disk::new(folder, bell.clone()),
            view: View::default(),
            questions: Questions::default(),
            circles: Circles::default(),
            drag: None,
            next_drags: VecDeque::new(),
            waker: Waker::from(Arc::new(bell.clone())),
            bell,
            waiting: VecDeque::new(),
            count: 0,
        }
    }

    pub(crate) fn count(&mut self) -> u64 {
        self.count = self.count.saturating_add(1);
        self.count
    }

    pub(crate) fn project_number(&self) -> Option<ProjectNumber> {
        self.project.as_ref().map(|project| project.number)
    }

    /// Names the scenes with unsaved edits as they are now, whatever waits in the row.
    pub(crate) fn list_unsaved(&self, project: ProjectNumber, reply: Reply<Vec<UnsavedScene>>) {
        reply.send(if Some(project) == self.project_number() {
            Ok(self.scenes.iter().filter_map(Opened::unsaved).collect())
        } else {
            Err(DeskError::OtherProject)
        });
    }

    /// Takes the text of a scene with unsaved edits as it is now, whatever waits in the row.
    pub(crate) fn copy(
        &self,
        project: ProjectNumber,
        scene: &PathInProject,
        reply: Reply<Option<SceneCopy>>,
    ) {
        reply.send(if Some(project) == self.project_number() {
            let opened = self.scenes.iter().find(|opened| opened.path == *scene);
            Ok(opened.and_then(Opened::copy))
        } else {
            Err(DeskError::OtherProject)
        });
    }

    pub(crate) fn folder(&self) -> Option<&ProjectRoot> {
        self.project.as_ref().map(|project| &project.root)
    }

    pub(crate) fn project_opened(&mut self, root: ProjectRoot) -> project::Opened {
        let number = ProjectNumber(self.count());
        let (app, news) = bounded(MOST_NEWS);
        let dragged = DragSlot::default();
        let asks = Arc::default();
        let refusals = Arc::default();
        self.project = Some(Current {
            number,
            root,
            app,
            dragged: Arc::clone(&dragged),
            asks: Arc::clone(&asks),
            refusals: Arc::clone(&refusals),
            reads_lists: ReadsLists::default(),
        });
        project::Opened {
            number,
            news,
            dragged,
            asks,
            refusals,
        }
    }

    /// Counts an edit of the person that the scene does not take.
    pub(crate) fn counts_for<A>(&self, author: &SceneAuthor, reply: Reply<A>) -> Reply<A> {
        match &self.project {
            Some(project) if *author == SceneAuthor::Person => reply.counts(&project.refusals),
            _ => reply,
        }
    }

    pub(crate) fn person_is_asked(&self) -> bool {
        let project = self.project.as_ref();
        project.is_some_and(|project| project.asks.load(Ordering::SeqCst) > 0)
    }

    /// Its news ends with it.
    pub(crate) fn project_closed(&mut self) {
        self.project = None;
        self.waiting.clear();
        self.circles = Circles::default();
        // A press after the question to close has no scene any more.
        self.drag = None;
        self.next_drags.clear();
        self.view.set_engine(None);
    }

    pub(crate) fn draw_with(&mut self, project: ProjectNumber, engine: Option<Arc<Engine>>) {
        if self.project_number() == Some(project) {
            self.end_drag();
            self.view.set_engine(engine);
        }
    }

    pub(crate) fn game_reads_lists(&mut self, project: ProjectNumber, now: ReadsLists) {
        if let Some(current) = self.project.as_mut().filter(|it| it.number == project) {
            current.reads_lists = now;
        }
    }

    pub(crate) fn reads_lists(&self) -> ReadsLists {
        let project = self.project.as_ref();
        project.map_or_else(ReadsLists::default, |project| project.reads_lists)
    }

    /// Lets the app see where things are during a drag.
    pub(crate) fn tell_dragged(&mut self, scene: &PathInProject, places: &[ThingAt]) {
        let view = DragView {
            scene: scene.clone(),
            places: places.to_vec(),
        };
        if let Some(project) = &self.project {
            let mut slot = project
                .dragged
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            if slot.replace(view).is_none() {
                drop(slot);
                self.tell(News::Dragged);
            }
        }
    }

    pub(crate) fn drag_is_over(&mut self) {
        if let Some(project) = &self.project {
            *project
                .dragged
                .lock()
                .unwrap_or_else(PoisonError::into_inner) = None;
            self.tell(News::DragOver);
        }
    }

    pub(crate) const fn waker(&self) -> &Waker {
        &self.waker
    }

    /// Does what can be done now.
    pub(crate) fn work(&mut self) {
        self.work_with_the_disk();
        loop {
            // Each time, because the questions behind a drag have their turn when it ends, before the next one.
            self.answer_questions();
            let before = self.drag.as_ref().map(Drag::number);
            self.work_on_drag();
            let has_ended = before.is_some() && before != self.drag.as_ref().map(Drag::number);
            self.tell_the_view();
            if !self.ask_about_drag() && !has_ended {
                break;
            }
        }
        self.watch_the_files();
        self.look_for_circles();
        self.tell_the_app();
    }

    /// Gives the engine what is new. Whoever hears of a change can then ask the engine about it.
    pub(crate) fn tell_the_view(&mut self) {
        let front = self.scenes.front();
        let front = front.map(|opened| opened.scene.document());
        for news in self.view.work(front, &self.waker) {
            self.tell(news);
        }
    }

    /// Returns how long the desk may rest when nobody rings.
    pub(crate) fn rest(&self) -> Duration {
        let drag = self.drag.as_ref().and_then(Drag::until);
        // A drag that ends is the next thing that everybody waits for.
        let questions = (!self.waits_for_a_drag()).then(|| self.questions.until());
        let until = drag.into_iter().chain(self.view.until());
        let until = until.chain(questions.flatten()).min();
        let left = until.map(|until| until.saturating_duration_since(Instant::now()));
        let mut scenes = self.scenes.iter();
        let rest =
            if !self.waiting.is_empty() || scenes.any(|opened| opened.scene.has_unsaved_edits()) {
                SHORT_REST
            } else {
                LONG_REST
            };
        left.map_or(rest, |left| rest.min(left))
    }

    /// Changes a scene, lets the view follow, and tells the app. Returns nothing when the scene is not
    /// open.
    ///
    /// `change` returns what it did, or an error when the scene is as it was. How the scene stands can
    /// be different in both cases.
    pub(crate) fn edit<T, E>(
        &mut self,
        path: &PathInProject,
        change: impl FnOnce(&mut Opened) -> Result<(T, Done), E>,
    ) -> Option<Result<T, E>> {
        let opened = self.scenes.get_mut(path)?;
        let before = opened.state();
        let (answer, done) = match change(opened) {
            Ok((answer, done)) => (Ok(answer), done),
            Err(error) => (Err(error), Done::default()),
        };
        let document = opened.scene.document();
        self.view.follow(path, document, &done);
        self.circles.hear(&done.changes, document);
        if opened.state() != before || !done.changes.is_empty() {
            self.tell_changes(path, to_message(&done.changes));
        }
        Some(answer)
    }

    /// Plans to tell the app what is different in a scene.
    pub(crate) fn tell_changes(&mut self, scene: &PathInProject, changes: SceneChanges) {
        let Some(state) = self.scenes.get(scene).map(Opened::state) else {
            return;
        };
        let mut changes = changes;
        if self.waiting.len() >= MOST_WAITING {
            self.forget_changes(scene);
            changes = SceneChanges::everything();
        }
        self.tell(News::Event(Event::SceneChanged {
            scene: scene.clone(),
            changes,
            state,
        }));
    }

    /// Tells the app when the folder was not in its place. Any thread that opens a file can see that.
    pub(crate) fn tell_about_the_folder(&mut self) {
        let seen = self.folder().map(ProjectRoot::take_seen);
        for wrong in seen.unwrap_or_default() {
            let found = match wrong {
                WrongFolder::Away => FolderFound::Nothing,
                WrongFolder::Another => FolderFound::Another,
            };
            self.tell(News::Event(Event::FolderMissing { found }));
        }
    }

    /// Forgets the news about changes of a scene that nobody took yet.
    pub(crate) fn forget_changes(&mut self, path: &PathInProject) {
        self.waiting.retain(
            |news| !matches!(news, News::Event(Event::SceneChanged { scene, .. }) if scene == path),
        );
    }

    /// Tells a problem that a scene has with its file or its list of undo.
    pub(crate) fn tell_problem(&mut self, scene: &PathInProject, trouble: Trouble) {
        let event = trouble.into_event(Some(scene.clone()), Some(scene.clone()));
        let news = News::Event(event);
        if !self.waiting.contains(&news) {
            self.tell(news);
        }
    }

    pub(crate) fn tell(&mut self, news: News) {
        self.waiting.push_back(news);
    }

    /// Gives the app as much news as it takes now.
    fn tell_the_app(&mut self) {
        let Some(project) = &self.project else {
            return;
        };
        while let Some(news) = self.waiting.pop_front() {
            if let Err(TrySendError::Full(news)) = project.app.try_send(news) {
                self.waiting.push_front(news);
                return;
            }
        }
    }
}
