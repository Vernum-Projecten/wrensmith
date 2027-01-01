// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::SystemTime;

use semver::Version;
use wrensmith_project::Stamp;

use crate::download::{self, End, Patience, Stop};
use crate::downloads::{Downloads, OpenDownloads, Ours};
use crate::keeper::Keeper;
use crate::memory::{Memory, MemoryFile};
use crate::place::{self, Prepared};
use crate::seal::Seal;
use crate::versions::{Release, is_test};
use crate::{Amount, Offer, Problem, Setup, State, Step, versions, web};

/// So many bytes come between two reports of a download.
const REPORT: u64 = 256 * 1024;

/// Says who wants to know about a new version.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Asked {
    /// A person. The answer always shows, also an error and a version that was skipped.
    ByPerson,
    /// The app itself. When it does not work, the state from before comes back.
    ByApp,
}

/// Says what happens after a new version has taken its place.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Next {
    /// The app ends.
    End,
    /// The app ends and the new version starts.
    StartAgain,
}

/// Finds, downloads and installs new versions. The app has one of these.
///
/// Each method returns at once, except [`Updates::open`] and [`Updates::put_in_place`].
pub struct Updates(Arc<Inner>);

struct Inner {
    setup: Setup,
    keeper: Keeper,
    installed: Option<PathBuf>,
    /// The program of that app, as it was when this one started.
    runs: Option<Stamp>,
    file: MemoryFile,
    downloads: Downloads,
    tell: Box<dyn Fn(&State) + Send + Sync>,
    /// Held for one change and its report, so that reports come in their order.
    telling: Mutex<()>,
    /// Held by the one job that reads or writes files.
    working: Mutex<()>,
    now: Mutex<Now>,
}

/// Everything that changes.
#[derive(Default)]
struct Now {
    state: State,
    memory: Memory,
    /// Counts the jobs. What an older one says no longer counts.
    job: u64,
    stop: Stop,
    release: Option<Release>,
    /// The version that takes its place when the app ends. It stays while the app asks for a newer one.
    kept: Option<Kept>,
    /// Is set until the server names a version that an earlier start had ready. It can be taken back.
    is_unsure: bool,
    /// Whether test versions count, which a person can change.
    has_tests: bool,
    /// The last answer was for another choice about them.
    is_old: bool,
    /// A question that came while that version was made ready again.
    waits: Option<(Asked, SystemTime)>,
}

impl Now {
    /// Says whether a version did not take its place, and nobody has seen it.
    fn has_untold_failure(&self) -> bool {
        let failed = matches!(
            self.state,
            State::Failed {
                step: Step::PutInPlace,
                ..
            }
        );
        failed && self.memory.placing.is_some()
    }
}

/// A version that is ready.
struct Kept {
    prepared: Prepared,
    offer: Arc<Offer>,
}

/// What an earlier start had ready.
struct Before {
    offer: Arc<Offer>,
    seal: Seal,
    release: Release,
    /// A person wants to hear about it later.
    is_for_later: bool,
}

impl fmt::Debug for Updates {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Updates")
            .field("keeper", &self.0.keeper)
            .field("state", &self.state())
            .finish_non_exhaustive()
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Updates {
    /// Finds out who looks after this installation, and cleans up after an update that ended in the
    /// middle. It asks the disk, so call it outside the interface thread.
    ///
    /// A version that was [`State::Ready`] when the app ended without [`Updates::put_in_place`] is
    /// [`State::Preparing`] now, and becomes ready again without a download. When that fails, nobody hears of it.
    /// [`Updates::is_due`] is true then, because the version can have been taken back.
    ///
    /// `tell` hears each new state, one after the other, from any thread. It may ask for
    /// [`Updates::state`], and it has to return at once.
    #[must_use]
    pub fn open(setup: Setup, tell: impl Fn(&State) + Send + Sync + 'static) -> Self {
        let (keeper, installed) = place::installation(&setup);
        let file = MemoryFile::in_folder(setup.folders.data());
        let downloads = Downloads::of(&setup.folders);
        let mut now = Now {
            memory: file.read(),
            has_tests: setup.source.has_tests,
            ..Now::default()
        };
        if let (Keeper::App, Some(app)) = (&keeper, &installed) {
            place::clean(app);
            downloads.remove(|ours| ours == Ours::Trial);
        }
        // After the cleaning, because that can bring the app back to its place.
        let runs = installed.as_deref().and_then(place::stamp);
        if let Some(version) = now.memory.placing.clone() {
            if version > setup.version {
                // A person decides whether it tries again. Each start says it until somebody has seen it.
                downloads.remove(|ours| ours == Ours::Ready);
                now.state = State::Failed {
                    step: Step::PutInPlace,
                    problem: Arc::new(Problem::NotInPlace(version)),
                    offer: None,
                };
            } else {
                now.memory.placing = None;
                file.write(&now.memory);
                downloads.remove(|_| true);
            }
        }
        let was_ready = match &now.state {
            State::Unknown if keeper == Keeper::App => {
                ready_before(&setup, &downloads, &now.memory)
            }
            _ => None,
        };
        let again = was_ready.map(|before| {
            now.state = State::Preparing(Arc::clone(&before.offer));
            now.release = Some(before.release);
            now.is_unsure = true;
            (before.offer, before.seal, before.is_for_later)
        });
        let updates = Self(Arc::new(Inner {
            setup,
            keeper,
            installed,
            runs,
            file,
            downloads,
            tell: Box::new(tell),
            telling: Mutex::default(),
            working: Mutex::default(),
            now: Mutex::new(now),
        }));
        if let Some((offer, seal, is_for_later)) = again {
            updates.0.make_ready_again(offer, seal, is_for_later);
        }
        updates
    }

    /// Returns the present state.
    #[must_use]
    pub fn state(&self) -> State {
        lock(&self.0.now).state.clone()
    }

    /// Returns who looks after this installation. Only [`Keeper::App`] has a download.
    #[must_use]
    pub fn keeper(&self) -> Keeper {
        self.0.keeper
    }

    /// Returns the app that an update replaces: the whole `.app` on macOS, the program on Windows, and the
    /// `AppImage` on Linux. Only [`Keeper::App`] has one.
    #[must_use]
    pub fn installed(&self) -> Option<&Path> {
        self.0.installed.as_deref()
    }

    /// Returns when GitHub last answered.
    #[must_use]
    pub fn last_checked(&self) -> Option<SystemTime> {
        lock(&self.0.now).memory.checked
    }

    /// Says whether a day has passed since the last check, so that the app may ask again by itself. It may also ask
    /// after [`Updates::take_test_versions`] changed something, and when an earlier start had a version ready, because that one can have been taken back.
    ///
    /// It may not ask while nobody has seen that a version did not take its place, see [`Updates::was_seen`]. The
    /// answer would hide that.
    ///
    /// Whether it may ask at all is a setting of the user.
    #[must_use]
    pub fn is_due(&self, now: SystemTime) -> bool {
        let present = lock(&self.0.now);
        !present.has_untold_failure()
            && (present.is_unsure || present.is_old || present.memory.is_due(now))
    }

    /// Says whether test versions count from now on. Without them, one that is on offer goes away, also when it is ready.
    /// Nothing asks for another version yet, see [`Updates::is_due`].
    pub fn take_test_versions(&self, takes: bool) {
        {
            let mut now = lock(&self.0.now);
            if now.has_tests == takes {
                return;
            }
            now.has_tests = takes;
            now.is_old = true;
        }
        if takes {
            return;
        }
        let begun = self.0.begin(|state| {
            let offer = state.offer()?;
            is_test(&offer.version).then_some(State::Unknown)
        });
        if let Some(job) = begun {
            // It is gone for the end of the app at once, and its files a moment later.
            let kept = lock(&self.0.now).kept.take();
            self.0
                .in_background(job, Step::Prepare, None, move |inner| {
                    drop(kept);
                    inner.downloads.remove(is_the_version);
                });
        }
    }

    /// Notes that a person has seen the present state. Until then every start says again that a version did not
    /// take its place.
    pub fn was_seen(&self) {
        let is_new = lock(&self.0.now).has_untold_failure();
        if is_new {
            self.0.remember(|memory| memory.placing = None);
        }
    }

    /// Asks for the newest version. It does nothing while other work goes on.
    ///
    /// A version that is ready stays so when the server still names it. When the server names another one, that one
    /// is on offer in its place, and the ready one is never installed. Without an answer the ready one still takes
    /// its place when the app ends, also while the state is [`State::Checking`] or [`State::Failed`].
    pub fn check(&self, asked: Asked, now: SystemTime) {
        self.0.check(asked, now);
    }

    /// Downloads the version on offer and lays it beside the app, until it is [`State::Ready`].
    ///
    /// It does nothing when there is no offer, or when the app does not replace itself.
    pub fn download(&self) {
        if self.0.keeper != Keeper::App {
            return;
        }
        let mut chosen = None;
        let begun = self.0.begin(|state| {
            let offer = match state {
                State::Offered(offer)
                | State::Declined(offer)
                | State::Failed {
                    offer: Some(offer), ..
                } => Arc::clone(offer),
                _ => return None,
            };
            chosen = Some(Arc::clone(&offer));
            let total = offer.size;
            Some(State::Downloading {
                offer,
                amount: Amount { done: 0, total },
            })
        });
        if let (Some(job), Some(offer)) = (begun, chosen) {
            // Who wants it now said "skip" or "later" before.
            self.0.remember(|memory| memory.wants_again(&offer.version));
            let kept = Some(Arc::clone(&offer));
            self.0
                .in_background(job, Step::Download, kept, move |inner| {
                    inner.fetch(job, &offer);
                });
        }
    }

    /// Stops a download. The version stays on offer.
    ///
    /// The state changes at once. The folder for downloads stays open until the download hears it, a moment later.
    pub fn stop(&self) {
        let _stopped = self.0.begin(|state| match state {
            State::Downloading { offer, .. } => Some(State::Offered(Arc::clone(offer))),
            _ => None,
        });
    }

    /// Does not tell about this version again, until a person asks. One that was ready is removed, and does not take
    /// its place.
    pub fn skip(&self) {
        let job = self.decline(|memory, version| memory.skipped = Some(version));
        let kept = job.and_then(|_| lock(&self.0.now).kept.take());
        if let (Some(job), Some(kept)) = (job, kept) {
            self.0
                .in_background(job, Step::Prepare, None, move |inner| inner.forget(kept));
        }
    }

    /// Tells about this version again after a day. One that is ready stays so, and takes its place when the app
    /// ends.
    pub fn remind_later(&self, now: SystemTime) {
        self.decline(|memory, version| memory.later = Some((version, now)));
    }

    fn decline(&self, remember: impl FnOnce(&mut Memory, Version)) -> Option<u64> {
        let mut declined = None;
        let job = self.0.begin(|state| match state {
            State::Offered(offer)
            | State::Ready(offer)
            | State::Declined(offer)
            | State::Failed {
                offer: Some(offer), ..
            } => {
                declined = Some(offer.version.clone());
                Some(State::Declined(Arc::clone(offer)))
            }
            _ => None,
        });
        if let Some(version) = declined {
            self.0.remember(|memory| remember(memory, version));
        }
        job
    }

    /// Puts the version that is ready in the place of the app. Call it at every end of the app, whatever the state
    /// is, as the last thing when all its programs have ended. It takes a moment.
    ///
    /// Returns the program to start once this one has ended. It is nothing when no version is ready, and
    /// always nothing with [`Next::End`]. On Windows it is nothing too: a script waits for the end of this
    /// program, installs the new version and starts it. So the app only has to end then.
    ///
    /// # Errors
    ///
    /// Returns a [`Problem`] when the system refuses. The app that is installed is then unchanged, and
    /// [`Updates::installed`] starts it again. The next start says [`Problem::NotInPlace`], also after a failure of
    /// the installer of Windows, which works after the app has ended. The one exception is [`Problem::Replaced`]: the
    /// ready version is gone then, and nobody hears of it. When Windows is ending the session, nothing
    /// begins, and the version is ready after the next start.
    pub fn put_in_place(&self, next: Next) -> Result<Option<PathBuf>, Arc<Problem>> {
        let Kept { prepared, offer } = {
            let mut now = lock(&self.0.now);
            if now.kept.is_none() {
                return Ok(None);
            }
            place::may_begin().map_err(Arc::new)?;
            let Some(kept) = now.kept.take() else {
                return Ok(None);
            };
            // An answer that comes now is too late.
            now.next_job();
            now.state = State::Ready(Arc::clone(&kept.offer));
            kept
        };
        if !self.0.still_has_its_place() {
            tracing::info!(
                "another app stands in the place of this one, so the new version goes away"
            );
            self.0.forget(Kept { prepared, offer });
            // The last answer was about another app, so the next start asks again.
            self.0.remember(|memory| memory.checked = None);
            let _job = self.0.begin(|_| Some(State::Unknown));
            return Err(Arc::new(Problem::Replaced));
        }
        self.0
            .remember(|memory| memory.placing = Some(offer.version.clone()));
        prepared.put_in_place(next).map_err(|problem| {
            let problem = Arc::new(problem);
            tracing::warn!(problem = problem.whole(), "the update failed");
            let shown = Arc::clone(&problem);
            let _job = self.0.begin(|_| {
                Some(State::Failed {
                    step: Step::PutInPlace,
                    problem: shown,
                    offer: Some(offer),
                })
            });
            problem
        })
    }
}

/// Returns the version that an earlier start had ready. When that is no use any more, its package goes away.
fn ready_before(setup: &Setup, downloads: &Downloads, memory: &Memory) -> Option<Before> {
    let kept = downloads
        .open()
        .ok()
        .and_then(|folder| Release::kept(&folder));
    let before = kept.and_then(|release| can_be_ready(setup, memory, release));
    if before.is_none() {
        downloads.remove(is_the_version);
    }
    before
}

/// The file about it has no signature, and needs none: the one of the package names the version too.
fn can_be_ready(setup: &Setup, memory: &Memory, release: Release) -> Option<Before> {
    let is_unwanted = is_test(&release.version) && !setup.source.has_tests;
    let is_skipped = memory.skipped.as_ref() == Some(&release.version);
    if release.version <= setup.version || is_unwanted || is_skipped {
        return None;
    }
    let package = release.package.as_ref()?;
    let seal = match Seal::of(package, &release.version, &setup.source.packages) {
        Ok(seal) => seal,
        Err(problem) => {
            tracing::info!(problem = problem.whole(), "a version is not ready any more");
            return None;
        }
    };
    Some(Before {
        is_for_later: !memory.wants(&release.version, SystemTime::now()),
        offer: Arc::new(Offer::new(&release, Keeper::App)),
        seal,
        release,
    })
}

/// Says whether something in the folder for downloads makes a version ready after the next start.
fn is_the_version(ours: Ours) -> bool {
    matches!(ours, Ours::Package | Ours::Ready)
}

impl Now {
    /// Stops the present job, and returns the number of the next one.
    fn next_job(&mut self) -> u64 {
        self.stop.stop();
        self.stop = Stop::default();
        self.job = self.job.wrapping_add(1);
        self.job
    }

    /// Says whether this is the version that is ready, with the same package.
    fn has_ready(&self, newest: &Release) -> bool {
        self.kept.is_some()
            && self.release.as_ref().is_some_and(|release| {
                release.version == newest.version && release.package == newest.package
            })
    }
}

impl Inner {
    /// Changes the state as a new job, and returns its number. What an earlier job says ends to count.
    fn begin(&self, change: impl FnOnce(&State) -> Option<State>) -> Option<u64> {
        let _telling = lock(&self.telling);
        let (job, state) = {
            let mut now = lock(&self.now);
            let state = change(&now.state)?;
            now.state = state.clone();
            (now.next_job(), state)
        };
        (self.tell)(&state);
        Some(job)
    }

    /// Changes the state for a job, unless that is no longer the present one.
    fn change(&self, job: u64, state: &State, also: impl FnOnce(&mut Now)) -> bool {
        let _telling = lock(&self.telling);
        {
            let mut now = lock(&self.now);
            if now.job != job {
                return false;
            }
            also(&mut now);
            now.state = state.clone();
        }
        (self.tell)(state);
        true
    }

    fn remember(&self, change: impl FnOnce(&mut Memory)) {
        let mut now = lock(&self.now);
        change(&mut now.memory);
        self.file.write(&now.memory);
    }

    fn in_background(
        self: &Arc<Self>,
        job: u64,
        step: Step,
        offer: Option<Arc<Offer>>,
        work: impl FnOnce(&Arc<Self>) + Send + 'static,
    ) {
        let inner = Arc::clone(self);
        let started = thread::Builder::new().name("update".into()).spawn(move || {
            let _working = lock(&inner.working);
            work(&inner);
        });
        if let Err(error) = started {
            self.fail(job, step, Problem::Other(error.into()), offer);
        }
    }

    fn fail(&self, job: u64, step: Step, problem: Problem, offer: Option<Arc<Offer>>) {
        tracing::warn!(problem = problem.whole(), ?step, "the update failed");
        let problem = Arc::new(problem);
        self.change(
            job,
            &State::Failed {
                step,
                problem,
                offer,
            },
            |_| {},
        );
    }

    fn check(self: &Arc<Self>, asked: Asked, now: SystemTime) {
        if asked == Asked::ByApp && lock(&self.now).has_untold_failure() {
            return;
        }
        let mut before = State::Unknown;
        let begun = self.begin(|state| {
            if state.is_busy() {
                return None;
            }
            before = state.clone();
            Some(State::Checking {
                offer: state.offer().cloned(),
            })
        });
        if let Some(job) = begun {
            self.in_background(job, Step::Check, None, move |inner| {
                inner.look(job, asked, now, &before);
            });
            return;
        }
        let mut present = lock(&self.now);
        if present.is_unsure && matches!(present.state, State::Preparing(_)) {
            present.waits = Some((asked, now));
        }
    }

    /// Says whether the app on the disk is still the one that runs. Somebody can put a newer one there meanwhile.
    fn still_has_its_place(&self) -> bool {
        let now = self.installed.as_deref().and_then(place::stamp);
        matches!((now, self.runs), (Some(now), Some(runs)) if now.is_same_file_as(&runs))
    }

    /// Removes a version that must not be installed any more.
    fn forget(&self, kept: Kept) {
        drop(kept);
        self.downloads.remove(is_the_version);
    }

    fn look(&self, job: u64, asked: Asked, now: SystemTime, before: &State) {
        let mut source = self.setup.source.clone();
        let found = loop {
            source.has_tests = lock(&self.now).has_tests;
            let found = versions::newest(&source, self.keeper, &self.setup.version);
            // A person can change that while the answer comes.
            if lock(&self.now).has_tests == source.has_tests {
                break found;
            }
        };
        let release = match found {
            Ok(newest) => newest,
            Err(error) if asked == Asked::ByApp => {
                tracing::info!(
                    problem = error.whole(),
                    "nobody knows whether there is a new version"
                );
                self.change(job, before, |_| {});
                return;
            }
            Err(error) => {
                self.fail(job, Step::Check, error, before.offer().cloned());
                return;
            }
        };
        self.remember(|memory| memory.checked = Some(now));
        let Some(release) = release else {
            self.forget_what_is_ready();
            self.change(job, &State::Newest { checked: now }, |now| {
                now.release = None;
                now.is_unsure = false;
                now.is_old = now.has_tests != source.has_tests;
            });
            return;
        };
        let offer = Arc::new(Offer::new(&release, self.keeper));
        let is_wanted =
            asked == Asked::ByPerson || lock(&self.now).memory.wants(&offer.version, now);
        // Nothing but a job of this kind and the end of the app takes it away, and an end counts as a new job.
        let is_ready = lock(&self.now).has_ready(&release);
        if !is_ready {
            self.forget_what_is_ready();
        }
        let state = match (is_wanted, is_ready) {
            (false, _) => State::Declined(Arc::clone(&offer)),
            (true, true) => State::Ready(Arc::clone(&offer)),
            (true, false) => State::Offered(Arc::clone(&offer)),
        };
        self.change(job, &state, |now| {
            if let Some(kept) = &mut now.kept {
                kept.offer = offer;
            }
            now.release = Some(release);
            now.is_unsure = false;
            now.is_old = now.has_tests != source.has_tests;
        });
    }

    /// Nobody hears of another version before the one that was ready is gone.
    fn forget_what_is_ready(&self) {
        // After the end of the app began, there is none.
        let kept = lock(&self.now).kept.take();
        if let Some(kept) = kept {
            self.forget(kept);
        }
    }

    fn keep_for_the_next_start(&self, release: &Release) {
        let kept = self
            .downloads
            .open()
            .and_then(|folder| release.keep(&folder));
        if let Err(problem) = kept {
            tracing::warn!(
                problem = problem.whole(),
                "the next start will not know that a version is ready"
            );
        }
    }

    /// Lays the version beside the app once more. Without it the app is as if it had never heard of it.
    fn make_ready_again(self: &Arc<Self>, offer: Arc<Offer>, seal: Seal, is_for_later: bool) {
        let job = lock(&self.now).job;
        self.in_background(job, Step::Prepare, None, move |inner| {
            let Some(app) = &inner.installed else { return };
            let prepared = inner.downloads.open().and_then(|folder| {
                Prepared::new(&folder, &seal, app, &offer.version, &inner.setup)
            });
            match prepared {
                Ok(prepared) => {
                    let state = if is_for_later {
                        State::Declined(Arc::clone(&offer))
                    } else {
                        State::Ready(Arc::clone(&offer))
                    };
                    inner.change(job, &state, |now| {
                        now.kept = Some(Kept { prepared, offer });
                    });
                }
                Err(problem) => {
                    tracing::warn!(problem = problem.whole(), "a version is not ready any more");
                    inner.downloads.remove(is_the_version);
                    inner.change(job, &State::Unknown, |now| {
                        now.release = None;
                        now.is_unsure = false;
                    });
                }
            }
            let waits = lock(&inner.now).waits.take();
            if let Some((asked, now)) = waits {
                inner.check(asked, now);
            }
        });
    }

    fn fetch(&self, job: u64, offer: &Arc<Offer>) {
        let kept = || Some(Arc::clone(offer));
        let (release, stop) = {
            let now = lock(&self.now);
            if now.job != job {
                return;
            }
            (now.release.clone(), now.stop.clone())
        };
        // The app is the keeper, so it has a place, and its offer comes with a release.
        let (Some(release), Some(app)) = (release, &self.installed) else {
            let problem = Problem::Other("nobody asked for this version".into());
            return self.fail(job, Step::Download, problem, kept());
        };
        let (folder, seal) = match self.download(job, offer, &release, app, &stop) {
            Ok(Some(found)) => found,
            Ok(None) => return,
            Err(problem) => return self.fail(job, Step::Download, problem, kept()),
        };
        if !self.change(job, &State::Preparing(Arc::clone(offer)), |_| {}) {
            return;
        }
        let prepared = Prepared::new(&folder, &seal, app, &offer.version, &self.setup);
        // Windows lets nobody remove an open folder, and whoever hears the next state may do that.
        drop(folder);
        match prepared {
            Ok(prepared) => {
                self.keep_for_the_next_start(&release);
                let offer = Arc::clone(offer);
                self.change(job, &State::Ready(Arc::clone(&offer)), |now| {
                    now.kept = Some(Kept { prepared, offer });
                });
            }
            Err(problem) => {
                if matches!(problem, Problem::DoesNotStart(_)) {
                    // Every day it would be the same. A person who asks can still try it again.
                    self.remember(|memory| memory.skipped = Some(offer.version.clone()));
                }
                self.fail(job, Step::Prepare, problem, kept());
            }
        }
    }

    /// Returns the folder and the seal of the package in it when that is whole, and nothing when somebody stopped the download.
    fn download(
        &self,
        job: u64,
        offer: &Arc<Offer>,
        release: &Release,
        app: &Path,
        stop: &Stop,
    ) -> Result<Option<(OpenDownloads, Seal)>, Problem> {
        let package = release
            .package
            .as_ref()
            .ok_or_else(|| Problem::Other("the version has no package".into()))?;
        let source = &self.setup.source;
        let seal = Seal::of(package, &release.version, &source.packages)?;
        place::check(app)?;
        let folder = self.downloads.make()?;
        // It makes room. The package stays, because it may be whole.
        folder.remove(|ours| ours != Ours::Package);
        let mut told = 0;
        let report = |done: u64| {
            if done < told || done.saturating_sub(told) >= REPORT || done == package.size {
                told = done;
                let state = State::Downloading {
                    offer: Arc::clone(offer),
                    amount: Amount {
                        done,
                        total: Some(package.size),
                    },
                };
                self.change(job, &state, |_| {});
            }
        };
        let patience = Patience::USUAL;
        let agent = web::for_large_files(source.is_here(), patience.silent);
        let end = download::fetch(package, &seal, &folder, &agent, patience, stop, report)?;
        Ok((end == End::Whole).then_some((folder, seal)))
    }
}
