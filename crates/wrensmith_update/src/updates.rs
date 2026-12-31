// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::fmt;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::SystemTime;

use semver::Version;

use crate::download::{self, End, Patience, Stop};
use crate::keeper::Keeper;
use crate::memory::{Memory, MemoryFile};
use crate::place::{self, Prepared};
use crate::seal::Seal;
use crate::versions::{Release, Signed};
use crate::{Amount, Fits, Offer, Problem, Setup, State, Step, system, versions, web};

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
    file: MemoryFile,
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
    release: Option<(Release, Signed)>,
    prepared: Option<Prepared>,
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
    ///
    /// `tell` hears each new state, one after the other, from any thread. It may ask for
    /// [`Updates::state`], and it has to return at once.
    #[must_use]
    pub fn open(setup: Setup, tell: impl Fn(&State) + Send + Sync + 'static) -> Self {
        let (keeper, installed) = place::installation(&setup);
        let file = MemoryFile::in_folder(setup.folders.data());
        let mut now = Now {
            memory: file.read(),
            ..Now::default()
        };
        if let (Keeper::App, Some(app)) = (&keeper, &installed) {
            place::clean(app);
            remove_trials(&setup);
        }
        if let Some(version) = now.memory.placing.take() {
            file.write(&now.memory);
            if version > setup.version {
                // A person decides whether it tries again.
                Signed::forget(&place::downloads(&setup.folders));
                now.state = State::Failed {
                    step: Step::PutInPlace,
                    problem: Arc::new(Problem::NotInPlace(version)),
                    offer: None,
                };
            } else {
                remove_downloads(&setup);
            }
        }
        let was_ready = match &now.state {
            State::Unknown if keeper == Keeper::App => ready_before(&setup, &now.memory),
            _ => None,
        };
        if let Some((offer, _)) = &was_ready {
            now.state = State::Preparing(Arc::clone(offer));
        }
        let updates = Self(Arc::new(Inner {
            setup,
            keeper,
            installed,
            file,
            tell: Box::new(tell),
            telling: Mutex::default(),
            working: Mutex::default(),
            now: Mutex::new(now),
        }));
        if let Some((offer, seal)) = was_ready {
            updates.0.make_ready_again(offer, seal);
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

    /// Returns when the app last read the file about versions.
    #[must_use]
    pub fn last_checked(&self) -> Option<SystemTime> {
        lock(&self.0.now).memory.checked
    }

    /// Says whether a day has passed since the last check, so that the app may ask again by itself.
    ///
    /// Whether it may ask at all is a setting of the user.
    #[must_use]
    pub fn is_due(&self, now: SystemTime) -> bool {
        lock(&self.0.now).memory.is_due(now)
    }

    /// Asks for the newest version. It does nothing while other work goes on or a version is ready.
    pub fn check(&self, asked: Asked, now: SystemTime) {
        let mut before = State::Unknown;
        let begun = self.0.begin(|state| {
            if state.is_busy() || matches!(state, State::Ready(_)) {
                return None;
            }
            before = state.clone();
            Some(State::Checking {
                offer: state.offer().cloned(),
            })
        });
        if let Some(job) = begun {
            self.0.in_background(job, Step::Check, None, move |inner| {
                inner.look(job, asked, now, &before);
            });
        }
    }

    /// Downloads the version on offer and lays it beside the app, until it is [`State::Ready`].
    ///
    /// It does nothing when there is no offer, when the system is too old for it, or when the app does not
    /// replace itself.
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
            if matches!(offer.fits, Fits::Needs { .. }) {
                return None;
            }
            chosen = Some(Arc::clone(&offer));
            let total = offer.size;
            Some(State::Downloading {
                offer,
                amount: Amount { done: 0, total },
            })
        });
        if let (Some(job), Some(offer)) = (begun, chosen) {
            let kept = Some(Arc::clone(&offer));
            self.0
                .in_background(job, Step::Download, kept, move |inner| {
                    inner.fetch(job, &offer);
                });
        }
    }

    /// Stops a download. The version stays on offer.
    pub fn stop(&self) {
        let _stopped = self.0.begin(|state| match state {
            State::Downloading { offer, .. } => Some(State::Offered(Arc::clone(offer))),
            _ => None,
        });
    }

    /// Does not tell about this version again, until a person asks.
    pub fn skip(&self) {
        self.decline(|memory, version| memory.skipped = Some(version));
    }

    /// Tells about this version again after a day.
    pub fn remind_later(&self, now: SystemTime) {
        self.decline(|memory, version| memory.later = Some((version, now)));
    }

    fn decline(&self, remember: impl FnOnce(&mut Memory, Version)) {
        let mut declined = None;
        let _job = self.0.begin(|state| match state {
            State::Offered(offer)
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
    }

    /// Puts a version that is [`State::Ready`] in the place of the app. Call it as the last thing before
    /// the app ends, when all its programs have ended. It takes a moment.
    ///
    /// Returns the program to start once this one has ended. It is nothing when no version is ready, and
    /// always nothing with [`Next::End`]. On Windows it is nothing too: a script waits for the end of this
    /// program, installs the new version and starts it. So the app only has to end then.
    ///
    /// # Errors
    ///
    /// Returns a [`Problem`] when the system refuses. The app that is installed is then unchanged, and
    /// [`Updates::installed`] starts it again. The next start says [`Problem::NotInPlace`], also after a failure of
    /// the installer of Windows, which works after the app has ended. When Windows is ending the session, nothing
    /// begins, and the version is ready after the next start.
    pub fn put_in_place(&self, next: Next) -> Result<Option<PathBuf>, Arc<Problem>> {
        place::may_begin().map_err(Arc::new)?;
        let (prepared, offer) = {
            let mut now = lock(&self.0.now);
            let State::Ready(offer) = &now.state else {
                return Ok(None);
            };
            let offer = Arc::clone(offer);
            let Some(prepared) = now.prepared.take() else {
                return Ok(None);
            };
            (prepared, offer)
        };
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

/// Returns the version that an earlier start had ready, and what its package has to be.
fn ready_before(setup: &Setup, memory: &Memory) -> Option<(Arc<Offer>, Seal)> {
    let signed = Signed::kept(&place::downloads(&setup.folders)).ok()?;
    let now = SystemTime::now();
    let found = signed
        .newest(&setup.source, Keeper::App, now)
        .and_then(|release| {
            let package = release.package.as_ref();
            let package = package.ok_or_else(|| Problem::NothingFits("no package".into()))?;
            let seal = Seal::of(package, &release.version, &setup.source.packages)?;
            Ok((release, seal))
        });
    let (release, seal) = match found {
        Ok(found) => found,
        Err(problem) => {
            tracing::info!(problem = problem.whole(), "a version is not ready any more");
            return None;
        }
    };
    if release.version <= setup.version || !memory.wants(&release.version, now) {
        return None;
    }
    // It started on this computer before.
    let offer = Offer::new(&release, Keeper::App, &setup.version, Fits::Yes);
    Some((Arc::new(offer), seal))
}

/// The package in our folder. The name is ours, and never one that a server gives.
fn package_file(setup: &Setup) -> PathBuf {
    place::downloads(&setup.folders).join(format!("Wrensmith.{}", place::PACKAGE))
}

/// Removes folders in which a new version was tried on Windows. One stays when the installer still wrote there.
fn remove_trials(setup: &Setup) {
    for entry in in_downloads(setup) {
        if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            drop(std::fs::remove_dir_all(entry.path()));
        }
    }
}

fn in_downloads(setup: &Setup) -> impl Iterator<Item = std::fs::DirEntry> {
    let folder = std::fs::read_dir(place::downloads(&setup.folders));
    folder.into_iter().flatten().flatten()
}

fn remove_downloads(setup: &Setup) {
    match std::fs::remove_dir_all(place::downloads(&setup.folders)) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => {
            tracing::debug!(%error, "an old download stays");
        }
        _ => {}
    }
}

impl Inner {
    /// Changes the state as a new job, and returns its number. What an earlier job says ends to count.
    fn begin(&self, change: impl FnOnce(&State) -> Option<State>) -> Option<u64> {
        let _telling = lock(&self.telling);
        let (job, state) = {
            let mut now = lock(&self.now);
            let state = change(&now.state)?;
            now.stop.stop();
            now.stop = Stop::default();
            now.job = now.job.wrapping_add(1);
            now.state = state.clone();
            (now.job, state)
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
        work: impl FnOnce(&Self) + Send + 'static,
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

    fn look(&self, job: u64, asked: Asked, now: SystemTime, before: &State) {
        let (release, signed) = match versions::newest(&self.setup.source, self.keeper, now) {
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
        if release.version <= self.setup.version {
            self.change(job, &State::Newest { checked: now }, |now| {
                now.release = None;
            });
            return;
        }
        let fits = system::fits(release.oldest.as_deref(), &self.setup.programs);
        let offer = Offer::new(&release, self.keeper, &self.setup.version, fits);
        let offer = Arc::new(offer);
        let wanted = asked == Asked::ByPerson || lock(&self.now).memory.wants(&offer.version, now);
        let state = if wanted {
            State::Offered(offer)
        } else {
            State::Declined(offer)
        };
        self.change(job, &state, |now| {
            now.release = Some((release, signed));
        });
    }

    /// Lays the version beside the app once more. Without it the app is as if it had never heard of it.
    fn make_ready_again(self: &Arc<Self>, offer: Arc<Offer>, seal: Seal) {
        let job = lock(&self.now).job;
        self.in_background(job, Step::Prepare, None, move |inner| {
            let Some(app) = &inner.installed else { return };
            let package = package_file(&inner.setup);
            let prepared = seal
                .check(&package)
                .and_then(|()| Prepared::new(&package, app, &offer.version, &inner.setup));
            match prepared {
                Ok(prepared) => {
                    inner.change(job, &State::Ready(offer), |now| {
                        now.prepared = Some(prepared);
                    });
                }
                Err(problem) => {
                    tracing::warn!(problem = problem.whole(), "a version is not ready any more");
                    remove_downloads(&inner.setup);
                    inner.change(job, &State::Unknown, |_| {});
                }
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
        let (Some((release, signed)), Some(app)) = (release, &self.installed) else {
            return;
        };
        let package = match self.download(job, offer, &release, app, &stop) {
            Ok(Some(package)) => package,
            Ok(None) => return,
            Err(problem) => return self.fail(job, Step::Download, problem, kept()),
        };
        if !self.change(job, &State::Preparing(Arc::clone(offer)), |_| {}) {
            return;
        }
        match Prepared::new(&package, app, &offer.version, &self.setup) {
            Ok(prepared) => {
                if let Err(error) = signed.keep(&place::downloads(&self.setup.folders)) {
                    tracing::warn!(%error, "the next start will not know that a version is ready");
                }
                self.change(job, &State::Ready(Arc::clone(offer)), |now| {
                    now.prepared = Some(prepared);
                });
            }
            Err(problem) => self.fail(job, Step::Prepare, problem, kept()),
        }
    }

    /// Returns the package when it is whole, and nothing when somebody stopped the download.
    fn download(
        &self,
        job: u64,
        offer: &Arc<Offer>,
        release: &Release,
        app: &Path,
        stop: &Stop,
    ) -> Result<Option<PathBuf>, Problem> {
        let package = release
            .package
            .as_ref()
            .ok_or_else(|| Problem::NothingFits("the version has no package".into()))?;
        let source = &self.setup.source;
        let seal = Seal::of(package, &release.version, &source.packages)?;
        place::check(app)?;
        let folder = place::downloads(&self.setup.folders);
        std::fs::create_dir_all(&folder).map_err(Problem::of_the_system)?;
        let file = package_file(&self.setup);
        self.remove_other_downloads(&file);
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
        let end = download::fetch(package, &seal, &file, &agent, patience, stop, report)?;
        Ok((end == End::Whole).then_some(file))
    }

    /// Makes room. The package stays, because it may be whole.
    fn remove_other_downloads(&self, package: &Path) {
        remove_trials(&self.setup);
        for entry in in_downloads(&self.setup) {
            if entry.path() != package {
                drop(std::fs::remove_file(entry.path()));
            }
        }
    }
}
