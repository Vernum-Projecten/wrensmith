// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Small pictures of the files of a project, for the lists in which a person looks for one (ADR 0061).
//!
//! A second engine draws them, one after the other. A model that is too large or breaks the graphics card ends only that
//! one, and the view of the scene goes on. It starts with the first picture that nobody kept, and ends when nobody wanted
//! one for a while.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime};

use async_channel::{Receiver, Sender};
use gpui_kit::{
    AnyWindowHandle, App, AppContext as _, AsyncApp, Context, FutureExt as _, RenderImage, Task,
    WeakEntity,
};
use image::{Frame, ImageFormat};
use wrensmith_link::app::{AskError, Engine as Link, News};
use wrensmith_link::message::{
    DrawSmallPicture, End, OpenProject, PathInProject, ProjectFolder, Refusal,
};
use wrensmith_project::small::{Small, SmallPictures};

use super::Engine;
use super::problems::Problem;
use super::process::Process;
use super::running::{ANSWERS, Stage};
use super::trusted::Trusted;
use crate::{projects, tools};

/// How many pixels a picture has at each side, for 56 on a fine screen.
const SIDE: u32 = 112;

/// How long the engine stays when nobody wants a picture.
const RESTS: Duration = Duration::from_secs(30);

/// How long one picture may take. A model of 200 MB takes two seconds.
const LONGEST: Duration = Duration::from_secs(60);

/// How often to look whether the engine of the view is there again.
const LOOKS: Duration = Duration::from_millis(500);

/// After a file of so many bytes the engine ends. It would keep the memory for the next ones.
const LARGE: u64 = 64 * 1024 * 1024;

/// After so many starts in a row that came to nothing, there are no more pictures until the project opens again.
const MOST_FAILED: u8 = 2;

/// After so many engines in a row that ended over a file, that file is not tried again.
const MOST_ENDS: u8 = 2;

/// Why a file has no small picture.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum NoPicture {
    /// Nothing is wrong with the file. There can be one later.
    NotNow,
    Because(Problem),
    /// It ended the engine, or took too long. It is not tried again until the file changes, and after a long wait also
    /// when the project opens again.
    EndedTheEngine,
}

/// Returns a small picture of a file in the project of this window, for the tests. The error is the reason.
pub fn small_picture(
    window: AnyWindowHandle,
    file: PathInProject,
    cx: &mut App,
) -> Task<Result<Arc<RenderImage>, String>> {
    let mut open = projects::the(cx).read(cx).all_open().into_iter();
    let Some((project, _)) = open.find(|(_, its)| *its == window) else {
        return Task::ready(Err("no project".to_owned()));
    };
    let engine = project.read(cx).engine().clone();
    let picture = engine.update(cx, |engine, cx| engine.small_picture(file, cx));
    cx.background_spawn(async move { picture.await.map_err(|why| format!("{why:?}")) })
}

/// What draws the pictures of one project.
pub(super) struct Painter {
    /// What tells the time in which this project is open from others. What was asked before the trust ended does not
    /// count after it.
    run: u128,
    wants: Option<Sender<Wanted>>,
    failed: u8,
    /// The last file, when it ended its engines. A second one right after it says that the fault is not in the files.
    ended_over: Option<PathInProject>,
    /// Dropping it ends the engine.
    work: Option<Task<()>>,
}

impl Default for Painter {
    fn default() -> Self {
        static LAST: AtomicU64 = AtomicU64::new(0);
        let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
        let now = now.unwrap_or_default().as_nanos();
        Self {
            run: now.saturating_add(LAST.fetch_add(1, Ordering::Relaxed).into()),
            wants: None,
            failed: 0,
            ended_over: None,
            work: None,
        }
    }
}

struct Wanted {
    file: PathInProject,
    folder: ProjectFolder,
    /// Closed as soon as nobody waits for it any more.
    gives: Sender<Result<Vec<u8>, NoPicture>>,
}

impl Engine {
    /// Returns a small picture of a model or a picture of the project. Dropping the task calls it off, unless it is
    /// drawn already. Then it is kept for the next time.
    pub(crate) fn small_picture(
        &self,
        file: PathInProject,
        cx: &Context<Self>,
    ) -> Task<Result<Arc<RenderImage>, NoPicture>> {
        // Nothing of a project is read before the person trusts it.
        let (Some(game), Some(folders)) = (&self.game, tools::folders(cx)) else {
            return Task::ready(Err(NoPicture::NotNow));
        };
        let looking = game.folder(cx);
        let kept = SmallPictures::new(&folders);
        let run = self.painter.run;
        cx.spawn(async move |this, cx| {
            let folder = looking.await.map_err(|_why| NoPicture::NotNow)?;
            let (of_folder, of_file) = (folder.clone(), file.clone());
            let found = move || known(&kept, &of_folder, &of_file, run);
            let png = if let Some(known) = cx.background_spawn(async move { found() }).await {
                known?
            } else {
                let (gives, answer) = async_channel::bounded(1);
                let wanted = Wanted {
                    file,
                    folder,
                    gives,
                };
                let asked = this.update(cx, |this, cx| {
                    // The trust can have ended meanwhile.
                    let is_same = this.painter.run == run;
                    is_same.then(|| this.paint(wanted, cx))
                });
                asked.ok().flatten().ok_or(NoPicture::NotNow)?;
                answer.recv().await.unwrap_or(Err(NoPicture::NotNow))?
            };
            let image = cx.background_spawn(async move { picture_from(&png) });
            image.await.ok_or(NoPicture::NotNow)
        })
    }

    fn paint(&mut self, wanted: Wanted, cx: &Context<Self>) {
        let wanted = match &self.painter.wants {
            Some(wants) => match wants.try_send(wanted) {
                Ok(()) => return,
                Err(error) => error.into_inner(),
            },
            None => wanted,
        };
        let (wants, wanted_ones) = async_channel::unbounded();
        drop(wants.try_send(wanted));
        self.painter.wants = Some(wants);
        self.painter.work =
            Some(cx.spawn(async move |this, cx| work(&this, wanted_ones, cx).await));
    }

    /// Whether the engine of the view needs the computer for itself now.
    const fn is_in_need(&self) -> bool {
        matches!(self.stage, Stage::Starts { .. })
    }

    const fn can_paint(&self) -> bool {
        self.painter.failed < MOST_FAILED && !matches!(self.stage, Stage::GaveUp(_))
    }
}

/// Returns what is known about a file, or nothing when it is to be tried.
fn known(
    kept: &SmallPictures,
    folder: &ProjectFolder,
    file: &PathInProject,
    run: u128,
) -> Option<Result<Vec<u8>, NoPicture>> {
    match kept.find(&folder.open().ok()?, file.as_str(), SIDE)? {
        Small::Picture(png) => Some(Ok(png)),
        Small::EndedTheEngine => Some(Err(NoPicture::EndedTheEngine)),
        Small::TookTooLong { run: at } => (at == run).then_some(Err(NoPicture::EndedTheEngine)),
    }
}

/// Reads a PNG. GPUI has blue first, as in `screen.rs`.
pub(crate) fn picture_from(png: &[u8]) -> Option<Arc<RenderImage>> {
    let picture = image::load_from_memory_with_format(png, ImageFormat::Png).ok()?;
    let mut picture = picture.into_rgba8();
    for pixel in picture.pixels_mut() {
        pixel.0.swap(0, 2);
    }
    Some(Arc::new(RenderImage::new(vec![Frame::new(picture)])))
}

/// An engine that draws small pictures.
struct Hand {
    link: Arc<Link>,
    /// The project that is open in it.
    folder: ProjectFolder,
    /// Ends with the engine.
    listens: Task<()>,
    /// Dropping it ends the process.
    _process: Process,
}

impl Drop for Hand {
    fn drop(&mut self) {
        // Then it ends in good order. Its process has a time limit in any case.
        self.link.ask(End {}, ANSWERS).let_go();
    }
}

/// Makes one picture after the other, until nobody wants one for a while.
async fn work(this: &WeakEntity<Engine>, wants: Receiver<Wanted>, cx: &mut AsyncApp) {
    let clock = cx.background_executor().clone();
    let mut hand = None;
    loop {
        let wanted = match wants.recv().with_timeout(RESTS, &clock).await {
            Ok(Ok(wanted)) => wanted,
            // The next one starts another engine.
            Ok(Err(_)) => return,
            Err(_) => {
                wants.close();
                // One can have come in the same moment.
                match wants.try_recv() {
                    Ok(wanted) => wanted,
                    Err(_) => return,
                }
            }
        };
        if wanted.gives.is_closed() {
            continue;
        }
        while this
            .read_with(cx, |this, _| this.is_in_need())
            .unwrap_or(false)
        {
            clock.timer(LOOKS).await;
        }
        // The same file can have waited twice.
        let known = this.read_with(cx, |this, cx| {
            let kept = SmallPictures::new(&tools::folders(cx)?);
            let (folder, file) = (wanted.folder.clone(), wanted.file.clone());
            let run = this.painter.run;
            Some(move || known(&kept, &folder, &file, run))
        });
        let known = match known.ok().flatten() {
            Some(known) => cx.background_spawn(async move { known() }).await,
            None => None,
        };
        let made = match known {
            Some(known) => known,
            None => make(this, &wanted, &mut hand, cx).await,
        };
        // Nobody waits for it any more when this fails.
        drop(wanted.gives.try_send(made));
    }
}

/// Makes the picture, and keeps what came of it.
///
/// A file is blamed only when two engines in a row ended over it. The second one is new, so it ends over nothing that was
/// before, such as another model or the driver of the graphics card that started again.
async fn make(
    this: &WeakEntity<Engine>,
    wanted: &Wanted,
    hand: &mut Option<Hand>,
    cx: &mut AsyncApp,
) -> Result<Vec<u8>, NoPicture> {
    let can_paint = this.read_with(cx, |this, _| this.can_paint());
    if !can_paint.unwrap_or(false) {
        return Err(NoPicture::NotNow);
    }
    let clock = cx.background_executor().clone();
    let mut asked = SystemTime::now();
    for _ in 0..MOST_ENDS {
        // The one before ended, and nobody waits for a second try.
        if wanted.gives.is_closed() {
            return Err(NoPicture::NotNow);
        }
        if hand.as_ref().is_none_or(|hand| !hand.can_draw_for(wanted)) {
            *hand = None;
            *hand = start(this, wanted.folder.clone(), cx).await;
        }
        let Some(own) = hand.as_ref() else {
            fail(this, cx);
            return Err(NoPicture::NotNow);
        };
        asked = SystemTime::now();
        let question = DrawSmallPicture {
            file: wanted.file.clone(),
            side: SIDE,
        };
        // It is drawn to the end, also when nobody waits for it any more. The next one would wait for it in any case,
        // and would look like the one that ended the engine. The link only has to wait longer than the clock here.
        let answer = own.link.ask(question, LONGEST.saturating_mul(2));
        match answer.with_timeout(LONGEST, &clock).await {
            Ok(Ok(picture)) => {
                works(this, cx);
                let png = picture.png.into_bytes();
                let files = picture.files;
                if keep(wanted, files, asked, Small::Picture(png.clone()), cx).await {
                    *hand = None;
                }
                return Ok(png);
            }
            Ok(Err(AskError::Refused(Refusal::NoPicture { problem, reason }))) => {
                works(this, cx);
                return Err(NoPicture::Because(Problem {
                    file: Some(wanted.file.clone()),
                    text: problem,
                    reason,
                }));
            }
            Ok(Err(AskError::Gone)) => {
                tracing::warn!("the engine for small pictures ended over a file");
                *hand = None;
            }
            Err(_) | Ok(Err(AskError::TimedOut)) => {
                tracing::warn!("a small picture took too long");
                *hand = None;
                let run = this.read_with(cx, |this, _| this.painter.run);
                let run = run.map_err(|_closed| NoPicture::NotNow)?;
                let files = vec![wanted.file.clone()];
                keep(wanted, files, asked, Small::TookTooLong { run }, cx).await;
                return Err(NoPicture::EndedTheEngine);
            }
            Ok(Err(error)) => {
                tracing::warn!(%error, "no small picture came");
                *hand = None;
                return Err(NoPicture::NotNow);
            }
        }
    }
    let before = this.update(cx, |this, _| {
        let before = this.painter.ended_over.replace(wanted.file.clone());
        if before.is_some() {
            // Two different files in a row: every engine ends here, such as with a broken driver.
            this.painter.failed = MOST_FAILED;
        }
        before
    });
    if let Some(before) = before.ok().flatten() {
        tracing::warn!("the engine for small pictures ends over every file");
        forget(wanted, before, cx).await;
        return Err(NoPicture::NotNow);
    }
    let files = vec![wanted.file.clone()];
    keep(wanted, files, asked, Small::EndedTheEngine, cx).await;
    Err(NoPicture::EndedTheEngine)
}

/// Notes that an engine lived through a file.
fn works(this: &WeakEntity<Engine>, cx: &mut AsyncApp) {
    // Fails when the window closed in the meantime.
    drop(this.update(cx, |this, _| {
        this.painter.failed = 0;
        this.painter.ended_over = None;
    }));
}

/// Takes the blame from a file of the same project.
async fn forget(wanted: &Wanted, file: PathInProject, cx: &AsyncApp) {
    let (folder, folders) = (wanted.folder.clone(), cx.update(|cx| tools::folders(cx)));
    cx.background_spawn(async move {
        if let (Some(folders), Ok(project)) = (folders, folder.open()) {
            SmallPictures::new(&folders).forget(&project, file.as_str(), SIDE);
        }
    })
    .await;
}

impl Hand {
    /// Whether it still lives and has the project of this file open.
    fn can_draw_for(&self, wanted: &Wanted) -> bool {
        self.folder == wanted.folder && !self.listens.is_ready()
    }
}

fn fail(this: &WeakEntity<Engine>, cx: &mut AsyncApp) {
    // Fails when the window closed in the meantime.
    drop(this.update(cx, |this, _| {
        this.painter.failed = this.painter.failed.saturating_add(1);
    }));
}

/// Keeps what came of a file. Returns whether the file is a large one.
async fn keep(
    wanted: &Wanted,
    files: Vec<PathInProject>,
    asked: SystemTime,
    what: Small,
    cx: &AsyncApp,
) -> bool {
    let (folder, file) = (wanted.folder.clone(), wanted.file.clone());
    let folders = cx.update(|cx| tools::folders(cx));
    cx.background_spawn(async move {
        let (Some(folders), Ok(project)) = (folders, folder.open()) else {
            return false;
        };
        let names: Vec<&str> = files.iter().map(PathInProject::as_str).collect();
        let kept = SmallPictures::new(&folders);
        if let Err(error) = kept.keep(&project, (file.as_str(), SIDE), &names, asked, &what) {
            tracing::warn!(%error, "a small picture is not kept");
        }
        let size = |file: &PathInProject| file.resolve(&project).ok()?.about().ok();
        let sizes = files.iter().filter_map(size).map(|about| about.length);
        sizes.fold(0, u64::saturating_add) > LARGE
    })
    .await
}

/// Starts an engine without a view, and opens the project in it.
async fn start(
    this: &WeakEntity<Engine>,
    folder: ProjectFolder,
    cx: &mut AsyncApp,
) -> Option<Hand> {
    let (programs, folders, bevy) = this
        .read_with(cx, |this, cx| {
            let bevy = this.game.as_ref().map(|game: &Trusted| game.bevy.clone())?;
            Some((tools::programs(cx), tools::folders(cx)?, bevy))
        })
        .ok()??;
    let process = Process::start(programs.await?, folders, bevy);
    let link = match process.joined().await {
        Ok(link) => Arc::new(link),
        Err(why) => {
            tracing::warn!(?why, "no engine for small pictures");
            return None;
        }
    };
    let own = Arc::clone(&link);
    // The app stops listening to an engine whose news nobody takes.
    let listens = cx.background_spawn(async move {
        while let Some(news) = own.next_news().await {
            if matches!(news, News::Gone { .. }) {
                return;
            }
        }
    });
    let question = OpenProject {
        folder: folder.clone(),
    };
    let opened = link.ask(question, ANSWERS).await;
    let hand = Hand {
        link,
        folder,
        listens,
        _process: process,
    };
    opened.is_ok().then_some(hand)
}

#[cfg(test)]
mod tests {
    use gpui_kit::{AppContext, TestAppContext};
    use wrensmith_project::{Build, Folders, ProjectRoot};

    use super::*;
    use crate::project::Project;
    use crate::scenes::open::tests::path;
    use crate::tools::Outside;

    /// Nothing of a project is read before the person trusts it.
    #[gpui_kit::test]
    async fn a_project_without_trust_has_no_pictures(cx: &mut TestAppContext) {
        let around = tempfile::tempdir().unwrap();
        cx.update(crate::start);
        let folders = Folders::inside(around.path(), Build::Release);
        let outside = Outside::usual(&folders).unwrap();
        cx.update(|cx| tools::connect(&folders, outside, cx));
        let root = ProjectRoot::open(around.path()).unwrap();
        let project = cx.update(|cx| cx.new(|cx| Project::new(root, cx)));
        let engine = project.read_with(cx, |project, _| project.engine().clone());
        let hut = path("assets/hut.glb");
        let asked = engine.update(cx, |engine, cx| engine.small_picture(hut, cx));
        assert_eq!(asked.await.err(), Some(NoPicture::NotNow));
        engine.read_with(cx, |engine, _| {
            assert!(engine.painter.work.is_none(), "no engine starts for it");
        });
    }
}
