// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::fmt;
use std::io;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::SystemTime;

use gpui_updater_core::{
    BundleVersion, CancelToken, CodeSigning, EngineConfig, Error, Release, UpdateEngine,
    UpdateSource, Verification, VersionBinding,
};
use semver::Version;

use crate::keeper::Keeper;
use crate::memory::{Memory, MemoryFile};
use crate::place::{self, Prepared};
use crate::{Amount, Fits, Offer, Problem, Setup, State, Step, system, versions};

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
    cancel: CancelToken,
    release: Option<Release>,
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
    /// `tell` hears each new state, one after the other, from any thread. It may ask for
    /// [`Updates::state`], and it has to return at once.
    #[must_use]
    pub fn open(setup: Setup, tell: impl Fn(&State) + Send + Sync + 'static) -> Self {
        let found = setup.installed.clone().map_or_else(
            || {
                place::installed().unwrap_or_else(|error| {
                    tracing::warn!(%error, "nobody knows where the app stands");
                    None
                })
            },
            Some,
        );
        let installed = found.map(place::real);
        let keeper = installed.as_deref().map_or(Keeper::Unknown, Keeper::of);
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
                now.state = State::Failed {
                    step: Step::PutInPlace,
                    problem: Arc::new(Problem::NotInPlace(version)),
                    offer: None,
                };
            } else {
                remove_downloads(&setup);
            }
        }
        Self(Arc::new(Inner {
            setup,
            keeper,
            installed,
            file,
            tell: Box::new(tell),
            telling: Mutex::default(),
            working: Mutex::default(),
            now: Mutex::new(now),
        }))
    }

    /// Returns the present state.
    #[must_use]
    pub fn state(&self) -> State {
        lock(&self.0.now).state.clone()
    }

    /// Returns who looks after this installation. Only [`Keeper::App`] has a download.
    #[must_use]
    pub fn keeper(&self) -> &Keeper {
        &self.0.keeper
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
    /// Returns a [`Problem`] when the system refuses. The app that is installed is then unchanged. The
    /// next start finds a failure of the installer of Windows, which works after the app has ended.
    pub fn put_in_place(&self, next: Next) -> Result<Option<PathBuf>, Arc<Problem>> {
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
            self.0.remember(|memory| memory.placing = None);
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

/// The release that our own reader found, for the library.
struct Found(Release);

impl UpdateSource for Found {
    fn fetch_latest(&self) -> Result<Release, Error> {
        Ok(self.0.clone())
    }
}

/// Insists on a signature of the package, and on the version inside that signature.
fn engine(setup: &Setup, installed: Option<&PathBuf>, release: &Release) -> UpdateEngine<Found> {
    let mut config = EngineConfig::new(setup.version.clone())
        .verification(Verification::Strict)
        .version_binding(VersionBinding::Required)
        .download_dir(place::downloads(&setup.folders));
    for key in setup.source.packages.all() {
        config = config.minisign_public_key(key);
    }
    if cfg!(target_os = "macos") {
        // The library looks for these in a disk image only. We look at the version and the team ourselves,
        // in the app that takes the place of the old one.
        config = config
            .bundle_version(BundleVersion::Ignore)
            .code_signing(CodeSigning::Off);
    }
    if let Some(app) = installed {
        config = config.install_root(app);
    }
    UpdateEngine::new(Found(release.clone()), config)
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
            now.cancel.cancel();
            now.cancel = CancelToken::new();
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
        let answer = versions::newest(&self.setup.source, now).and_then(|newest| {
            let engine = engine(&self.setup, self.installed.as_ref(), &newest.release);
            Ok(engine.check()?.map(|release| (release, newest.oldest)))
        });
        let release = match answer {
            Ok(release) => release,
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
        let Some((release, oldest)) = release else {
            self.change(job, &State::Newest { checked: now }, |now| {
                now.release = None;
            });
            return;
        };
        let fits = system::fits(oldest.as_deref(), &self.setup.programs);
        let offer = Arc::new(Offer::new(&release, &self.setup.version, fits));
        let wanted = asked == Asked::ByPerson || lock(&self.now).memory.wants(&offer.version, now);
        let state = if wanted {
            State::Offered(offer)
        } else {
            State::Declined(offer)
        };
        self.change(job, &state, |now| now.release = Some(release));
    }

    fn fetch(&self, job: u64, offer: &Arc<Offer>) {
        let kept = || Some(Arc::clone(offer));
        let (release, cancel) = {
            let now = lock(&self.now);
            if now.job != job {
                return;
            }
            (now.release.clone(), now.cancel.clone())
        };
        // The keeper is the app itself, so it has a place, and an offer comes with its release.
        let (Some(release), Some(app)) = (release, &self.installed) else {
            return;
        };
        self.remove_other_downloads(&release);
        let mut told = 0;
        let downloaded = place::check(app).and_then(|()| {
            let report = |done: u64, total| {
                if done < told || done.saturating_sub(told) >= REPORT {
                    told = done;
                    let state = State::Downloading {
                        offer: Arc::clone(offer),
                        amount: Amount { done, total },
                    };
                    self.change(job, &state, |_| {});
                }
            };
            let engine = engine(&self.setup, Some(app), &release);
            match engine.download_cancellable(&release, &cancel, report) {
                Ok(package) => Ok(Some(package)),
                Err(Error::Cancelled) => Ok(None),
                Err(error) => Err(error.into()),
            }
        });
        let package = match downloaded {
            Ok(Some(package)) => package,
            Ok(None) => return,
            Err(problem) => return self.fail(job, Step::Download, problem, kept()),
        };
        if !self.change(job, &State::Preparing(Arc::clone(offer)), |_| {}) {
            return;
        }
        match Prepared::new(package.path(), app, &offer.version, &self.setup) {
            Ok(prepared) => {
                self.change(job, &State::Ready(Arc::clone(offer)), |now| {
                    now.prepared = Some(prepared);
                });
            }
            Err(problem) => self.fail(job, Step::Prepare, problem, kept()),
        }
    }

    /// Makes room. The package of this release stays, because it may be whole.
    fn remove_other_downloads(&self, release: &Release) {
        remove_trials(&self.setup);
        for entry in in_downloads(&self.setup) {
            if entry.file_name() != *release.asset.name {
                drop(std::fs::remove_file(entry.path()));
            }
        }
    }
}
